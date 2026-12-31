//! What a settings page shows: one setting's kind, default and limits, described once and
//! drawn by the loader's settings UI. The values themselves live in `config.toml`.

use crate::Val;

/// What kind of control a [`SettingSpec`] gets in the settings tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum SettingKind {
    /// A switch; the value is a JSON boolean.
    Bool,
    /// A number field; the value is a JSON number.
    Number,
    /// A text field; the value is a JSON string.
    Text,
    /// One of [`SettingSpec::options`] (strings or numbers, as Vencord's select settings).
    Choice,
    /// A list of strings (ids, words, links), one per line; the value is a JSON array of strings.
    List,
}

impl SettingKind {
    /// The name used in a settings declaration (`kind = "bool"`).
    pub fn name(self) -> &'static str {
        match self {
            SettingKind::Bool => "bool",
            SettingKind::Number => "number",
            SettingKind::Text => "text",
            SettingKind::Choice => "choice",
            SettingKind::List => "list",
        }
    }

    /// The kind a declaration name stands for.
    pub fn from_name(name: &str) -> Option<SettingKind> {
        Some(match name {
            "bool" => SettingKind::Bool,
            "number" => SettingKind::Number,
            "text" => SettingKind::Text,
            "choice" => SettingKind::Choice,
            "list" => SettingKind::List,
            _ => return None,
        })
    }

    /// Whether `value` has this kind's JSON shape (for [`SettingKind::Choice`], also whether it
    /// is one of `options`).
    pub fn accepts(self, value: &Val, options: &[Val]) -> bool {
        match self {
            SettingKind::Bool => matches!(value, Val::Bool(_)),
            SettingKind::Number => matches!(value, Val::Int(_) | Val::Big(_) | Val::Float(_)),
            SettingKind::Text => matches!(value, Val::Str(_)),
            SettingKind::Choice => options.contains(value),
            SettingKind::List => {
                matches!(value, Val::List(items) if items.iter().all(|i| matches!(i, Val::Str(_))))
            }
        }
    }
}

/// One setting, as a settings page describes it. Only a description: the value still comes
/// from `config.toml`, and a key missing here is still read.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct SettingSpec {
    /// The key the value is read by (the name in the config section).
    pub key: String,
    pub kind: SettingKind,
    /// The value used when the user has set nothing.
    pub default: Val,
    /// The allowed values of a [`SettingKind::Choice`]; empty for the other kinds.
    pub options: Vec<Val>,
    /// A key of the i18n bundles, shown translated (the key itself when the bundle lacks it).
    pub label: String,
    /// The lowest value a [`SettingKind::Number`] accepts; a lower one is raised to it.
    pub min: Option<f64>,
    /// The highest value a [`SettingKind::Number`] accepts; a higher one is cut to it.
    pub max: Option<f64>,
}

impl SettingSpec {
    pub fn new(
        key: impl Into<String>,
        kind: SettingKind,
        default: Val,
        label: impl Into<String>,
    ) -> SettingSpec {
        SettingSpec {
            key: key.into(),
            kind,
            default,
            options: Vec::new(),
            label: label.into(),
            min: None,
            max: None,
        }
    }

    /// A [`SettingKind::Number`] limited to `min..=max`: the settings tab clamps what the user
    /// types and shows the limit beside the label.
    pub fn ranged(self, min: f64, max: f64) -> SettingSpec {
        SettingSpec {
            min: Some(min),
            max: Some(max),
            ..self
        }
    }

    /// The limits as they came over a wire, either side open.
    pub fn limits(self, min: Option<f64>, max: Option<f64>) -> SettingSpec {
        SettingSpec { min, max, ..self }
    }

    /// `value` brought into [`SettingSpec::min`]..=[`SettingSpec::max`]; anything but a number,
    /// and every value of a spec without limits, comes back unchanged. A whole number stays one.
    pub fn clamped(&self, value: &Val) -> Val {
        if self.kind != SettingKind::Number {
            return value.clone();
        }
        let x = match value {
            Val::Int(i) => *i as f64,
            Val::Big(i) => *i as f64,
            Val::Float(f) => *f,
            _ => return value.clone(),
        };
        let mut y = x;
        if let Some(min) = self.min {
            y = y.max(min);
        }
        if let Some(max) = self.max {
            y = y.min(max);
        }
        if y == x {
            value.clone()
        } else if y.fract() == 0.0 && y.abs() < 9e15 {
            Val::Int(y as i64)
        } else {
            Val::Float(y)
        }
    }

    /// A [`SettingKind::Choice`] setting.
    pub fn choice(
        key: impl Into<String>,
        options: Vec<Val>,
        default: Val,
        label: impl Into<String>,
    ) -> SettingSpec {
        SettingSpec {
            options,
            ..SettingSpec::new(key, SettingKind::Choice, default, label)
        }
    }

    /// Why this spec is broken (`None` when it is fine): the default must fit the kind, and only
    /// a choice has options (at least one, no duplicates).
    pub fn problem(&self) -> Option<String> {
        if self.key.trim().is_empty() {
            return Some("setting key is empty".into());
        }
        if self.label.trim().is_empty() {
            return Some(format!("setting {:?} has an empty label", self.key));
        }
        if (self.min.is_some() || self.max.is_some()) && self.kind != SettingKind::Number {
            return Some(format!(
                "setting {:?} has limits but is not a number",
                self.key
            ));
        }
        if let (Some(lo), Some(hi)) = (self.min, self.max)
            && lo > hi
        {
            return Some(format!("setting {:?}: min is above max", self.key));
        }
        match self.kind {
            SettingKind::Choice => {
                if self.options.is_empty() {
                    return Some(format!("choice setting {:?} has no options", self.key));
                }
                for (i, o) in self.options.iter().enumerate() {
                    if self.options[..i].contains(o) {
                        return Some(format!("setting {:?} lists option {o:?} twice", self.key));
                    }
                }
            }
            _ if !self.options.is_empty() => {
                return Some(format!(
                    "setting {:?} has options but is not a choice",
                    self.key
                ));
            }
            _ => {}
        }
        if !self.kind.accepts(&self.default, &self.options) {
            return Some(format!(
                "setting {:?}: the default {:?} is not a {}",
                self.key,
                self.default,
                self.kind.name()
            ));
        }
        None
    }
}
