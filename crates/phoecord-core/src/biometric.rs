//! The OS's own user verification: Windows Hello on Windows, Touch ID (with the Mac's
//! password behind it) on macOS. The fingerprint lock (`[phoenix] fingerprint_lock`) asks
//! here before Phoenix is started, and the settings page asks here before the lock is
//! turned on or off.
//!
//! The OS decides what counts: Windows Hello also takes a PIN and a face, macOS falls back
//! to the account password. There is no fingerprint-only mode to ask for, and no secret
//! comes back: the answer is only whether the person at the keyboard verified.
//!
//! Linux has no implementation yet: [`availability`] says so, so the lock cannot be turned
//! on there and nobody is shut out by a reader PhoeCord cannot talk to. fprintd over D-Bus
//! is the way in when it is done; it was left out rather than pull the whole zbus stack
//! into every crate that depends on core, the loader DLL included.

/// How one verification ended. Only [`Outcome::Verified`] lets anything proceed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The OS verified the person (finger, face, PIN or password, as the OS allows).
    Verified,
    /// The person cancelled, or the OS cancelled for them (a timeout, another prompt).
    Cancelled,
    /// No verification can be had on this PC: no reader, nothing enrolled, policy forbids
    /// it, or this OS has no implementation yet. The string says which, for the log.
    Unavailable(String),
    /// Verification was possible and did not pass, or the OS call itself failed.
    Failed(String),
}

impl Outcome {
    pub fn is_verified(&self) -> bool {
        matches!(self, Outcome::Verified)
    }
}

/// Whether verification could be asked for at all on this PC, checked before the lock is
/// turned on so nobody locks themselves out with a reader that is not there. `Err` says
/// why not, in words for the log and the settings page.
pub fn availability() -> Result<(), String> {
    imp::availability()
}

/// Asks the OS to verify the person at the keyboard, showing `reason` in its prompt, and
/// blocks until they answer. Call it on a thread of PhoeCord's own, never on a UI thread
/// that has to keep drawing: the prompt is the OS's, but this call waits for it.
pub fn verify(reason: &str) -> Outcome {
    imp::verify(&sanitize_reason(reason))
}

/// The prompt text as the OS can show it: one line, no NUL or control
/// characters (which truncate or garble the system prompt), bounded, and
/// never empty (an empty reason is an invalid argument to LocalAuthentication
/// and a blank Hello prompt).
fn sanitize_reason(reason: &str) -> String {
    let cleaned: String = reason
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let cleaned = cleaned.trim();
    if cleaned.is_empty() {
        return "Verify it's you".to_string();
    }
    cleaned.chars().take(200).collect()
}

/// What a LocalAuthentication `LAError` code means here, kept outside the macOS
/// module so the mapping is tested on every platform.
#[cfg(any(target_os = "macos", test))]
fn la_outcome(success: bool, code: isize) -> Outcome {
    match (success, code) {
        (true, _) => Outcome::Verified,
        // userCancel, userFallback (chose another way, which this policy then
        // does not offer), systemCancel, appCancel.
        (false, -2 | -3 | -4 | -9) => Outcome::Cancelled,
        // passcodeNotSet, biometryNotAvailable, biometryNotEnrolled,
        // biometryLockout, notInteractive (no UI session to ask in).
        (false, -8..=-5 | -1004) => {
            Outcome::Unavailable(format!("Touch ID is not available (error {code})"))
        }
        (false, _) => Outcome::Failed(format!("Touch ID did not pass (error {code})")),
    }
}

#[cfg(windows)]
mod imp {
    use super::Outcome;
    use windows::Security::Credentials::UI::{
        UserConsentVerificationResult, UserConsentVerifier, UserConsentVerifierAvailability,
    };
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::WinRT::{
        IUserConsentVerifierInterop, RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, SW_SHOW, SetForegroundWindow, ShowWindow, WS_EX_TOOLWINDOW,
        WS_EX_TOPMOST, WS_POPUP,
    };
    use windows::core::{HSTRING, PCWSTR};

    /// Runs `work` on a fresh thread with a WinRT apartment of its own: the caller may be
    /// the loader inside Phoenix, whose threads and apartment are the client's, and the
    /// prompt must not depend on either.
    fn on_thread<T: Send + 'static>(
        work: impl FnOnce() -> T + Send + 'static,
        patience: std::time::Duration,
    ) -> Option<T> {
        // Spawned through the builder so a thread that cannot be made is a
        // failed verification, not a panic in the caller; waited on with a
        // limit so a prompt that never answers cannot hang the launch for
        // ever (the thread and its prompt are left behind, and a late answer
        // goes nowhere).
        let (sender, answers) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .name("phoecord-hello".into())
            .spawn(move || {
                let _ = sender.send(work());
            })
            .ok()?;
        answers.recv_timeout(patience).ok()
    }

    struct Apartment;

    impl Apartment {
        fn init() -> Result<Apartment, String> {
            // SAFETY: a fresh thread of ours; the matching RoUninitialize is in Drop.
            unsafe { RoInitialize(RO_INIT_MULTITHREADED) }
                .map(|()| Apartment)
                .map_err(|e| format!("Windows Runtime would not start: {e}"))
        }
    }

    impl Drop for Apartment {
        fn drop(&mut self) {
            // SAFETY: this thread called RoInitialize and got the apartment.
            unsafe { RoUninitialize() }
        }
    }

    /// The 1x1 window the Hello prompt is parented to: a desktop app has no window of its
    /// own to give `RequestVerificationForWindowAsync`, and `launch` runs hidden. It is
    /// the system's own STATIC class, so nothing is registered; topmost and in front, so
    /// the prompt it owns comes up over whatever is on screen.
    struct Owner(HWND);

    impl Owner {
        fn new() -> Option<Owner> {
            let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
            // SAFETY: the class name is NUL-terminated and lives through the call; no
            // parent, menu, instance or parameter is given.
            let hwnd = unsafe {
                CreateWindowExW(
                    WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                    PCWSTR(class.as_ptr()),
                    PCWSTR::null(),
                    WS_POPUP,
                    0,
                    0,
                    1,
                    1,
                    None,
                    None,
                    None,
                    None,
                )
            }
            .ok()?;
            // SAFETY: the window was just made on this thread.
            unsafe {
                let _ = ShowWindow(hwnd, SW_SHOW);
                let _ = SetForegroundWindow(hwnd);
            }
            Some(Owner(hwnd))
        }
    }

    impl Drop for Owner {
        fn drop(&mut self) {
            // SAFETY: made on this thread, and the prompt it owned has answered.
            unsafe {
                let _ = DestroyWindow(self.0);
            }
        }
    }

    fn outcome(result: UserConsentVerificationResult) -> Outcome {
        match result {
            UserConsentVerificationResult::Verified => Outcome::Verified,
            UserConsentVerificationResult::Canceled => Outcome::Cancelled,
            UserConsentVerificationResult::DeviceNotPresent
            | UserConsentVerificationResult::NotConfiguredForUser
            | UserConsentVerificationResult::DisabledByPolicy => {
                Outcome::Unavailable(format!("Windows Hello: {result:?}"))
            }
            _ => Outcome::Failed(format!("Windows Hello: {result:?}")),
        }
    }

    pub fn availability() -> Result<(), String> {
        on_thread(
            || {
                let _apartment = Apartment::init()?;
                let operation = UserConsentVerifier::CheckAvailabilityAsync()
                    .map_err(|e| format!("Windows Hello could not be asked: {e}"))?;
                match operation.join() {
                    Ok(UserConsentVerifierAvailability::Available) => Ok(()),
                    Ok(other) => Err(format!("Windows Hello is not available: {other:?}")),
                    Err(e) => Err(format!("Windows Hello could not be asked: {e}")),
                }
            },
            std::time::Duration::from_secs(30),
        )
        .unwrap_or_else(|| Err("the Windows Hello check did not run".to_string()))
    }

    pub fn verify(reason: &str) -> Outcome {
        let reason = reason.to_string();
        on_thread(
            move || {
                let _apartment = match Apartment::init() {
                    Ok(apartment) => apartment,
                    Err(why) => return Outcome::Failed(why),
                };
                let Some(owner) = Owner::new() else {
                    return Outcome::Failed("no window for the Windows Hello prompt".to_string());
                };
                let interop = match windows::core::factory::<
                    UserConsentVerifier,
                    IUserConsentVerifierInterop,
                >() {
                    Ok(interop) => interop,
                    Err(e) => return Outcome::Failed(format!("Windows Hello is missing: {e}")),
                };
                let message = HSTRING::from(reason.as_str());
                // SAFETY: the window is ours and lives until the operation answers; the
                // message is a valid HSTRING for the call.
                let operation = unsafe {
                    interop.RequestVerificationForWindowAsync::<
                    windows_future::IAsyncOperation<UserConsentVerificationResult>,
                >(owner.0, &message)
                };
                match operation.and_then(|operation| operation.join()) {
                    Ok(result) => outcome(result),
                    Err(e) => Outcome::Failed(format!("Windows Hello failed: {e}")),
                }
            },
            // As long as the macOS prompt is given; after that the launch is
            // refused rather than left waiting on a prompt nobody answers.
            std::time::Duration::from_secs(5 * 60),
        )
        .unwrap_or_else(|| Outcome::Failed("the Windows Hello prompt did not run".to_string()))
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn only_verified_passes() {
            assert!(outcome(UserConsentVerificationResult::Verified).is_verified());
            assert_eq!(
                outcome(UserConsentVerificationResult::Canceled),
                Outcome::Cancelled
            );
            assert!(matches!(
                outcome(UserConsentVerificationResult::DeviceNotPresent),
                Outcome::Unavailable(_)
            ));
            assert!(matches!(
                outcome(UserConsentVerificationResult::RetriesExhausted),
                Outcome::Failed(_)
            ));
        }
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use super::Outcome;
    use std::ffi::{CString, c_char, c_void};
    use std::sync::mpsc::{Sender, channel};
    use std::time::Duration;

    type Id = *mut c_void;
    type Sel = *const c_void;

    #[link(name = "objc")]
    unsafe extern "C" {
        fn objc_getClass(name: *const c_char) -> Id;
        fn sel_registerName(name: *const c_char) -> Sel;
        /// Never called as declared: only through a pointer of the method's own signature.
        fn objc_msgSend();
        fn objc_autoreleasePoolPush() -> *mut c_void;
        fn objc_autoreleasePoolPop(pool: *mut c_void);
    }

    // LocalAuthentication and Foundation, linked so LAContext and NSString are there to
    // ask for by name. No entitlement is needed to evaluate a policy.
    #[link(name = "LocalAuthentication", kind = "framework")]
    unsafe extern "C" {}
    #[link(name = "Foundation", kind = "framework")]
    unsafe extern "C" {}

    unsafe extern "C" {
        /// The isa of a block that is never copied or disposed of (libSystem).
        static _NSConcreteGlobalBlock: c_void;
    }

    /// Sends `$sel` to `$to` with the arguments given by type, returning `$ret`.
    macro_rules! send {
        ($to:expr, $sel:literal -> $ret:ty $(, $arg:expr => $ty:ty)*) => {{
            let f: unsafe extern "C" fn(Id, Sel $(, $ty)*) -> $ret =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            f($to, sel_registerName($sel.as_ptr()) $(, $arg)*)
        }};
    }

    /// `LAPolicyDeviceOwnerAuthentication`: Touch ID first, the Mac's password behind it.
    const POLICY: isize = 2;
    /// How long the prompt may stay unanswered before the launch gives up. The block and
    /// its sender are leaked then, so a late answer writes into memory that is still there.
    const PATIENCE: Duration = Duration::from_secs(5 * 60);

    /// The reply block `evaluatePolicy:localizedReason:reply:` wants, built by hand: a
    /// global block (never copied, so the captured sender is read where it lies) whose
    /// invoke sends the answer down the channel. It lives in a Box until the answer, or
    /// forever on a timeout.
    #[repr(C)]
    struct Block {
        isa: *const c_void,
        flags: i32,
        reserved: i32,
        invoke: unsafe extern "C" fn(*mut Block, i8, Id),
        descriptor: *const Descriptor,
        sender: *mut c_void,
    }

    #[repr(C)]
    struct Descriptor {
        reserved: usize,
        size: usize,
    }

    static DESCRIPTOR: Descriptor = Descriptor {
        reserved: 0,
        size: std::mem::size_of::<Block>(),
    };

    /// `BLOCK_IS_GLOBAL`: the runtime neither copies nor disposes of the block.
    const BLOCK_IS_GLOBAL: i32 = 1 << 28;

    unsafe extern "C" fn reply(block: *mut Block, success: i8, error: Id) {
        // SAFETY: the block is ours and its sender was put there by `verify`, which waits
        // for this one answer; the error, when there is one, is an NSError.
        unsafe {
            let sender = Box::from_raw((*block).sender as *mut Sender<(bool, isize)>);
            let code = if error.is_null() {
                0
            } else {
                send!(error, c"code" -> isize)
            };
            let _ = sender.send((success != 0, code));
        }
    }

    /// A new `LAContext`, or null when the class is not there. The caller releases it.
    unsafe fn context() -> Id {
        // SAFETY: the class and selectors are LocalAuthentication's own; a missing class
        // gives null, which the caller checks before sending anything else.
        unsafe {
            let class = objc_getClass(c"LAContext".as_ptr());
            if class.is_null() {
                return std::ptr::null_mut();
            }
            let made = send!(class, c"alloc" -> Id);
            if made.is_null() {
                return made;
            }
            send!(made, c"init" -> Id)
        }
    }

    /// Whether the policy can be evaluated, and the `LAError` code when it cannot.
    unsafe fn can_evaluate(context: Id) -> (bool, isize) {
        let mut error: Id = std::ptr::null_mut();
        // SAFETY: the context is a live LAContext and the error slot is ours.
        let ok = unsafe {
            send!(context, c"canEvaluatePolicy:error:" -> i8,
                POLICY => isize, &mut error as *mut Id => *mut Id)
        };
        let code = if error.is_null() {
            0
        } else {
            // SAFETY: a non-null error from canEvaluatePolicy is an NSError.
            unsafe { send!(error, c"code" -> isize) }
        };
        (ok != 0, code)
    }

    pub fn availability() -> Result<(), String> {
        // SAFETY: the pool is popped on every way out; the context is released the same.
        unsafe {
            let pool = objc_autoreleasePoolPush();
            let context = context();
            let answer = if context.is_null() {
                Err("Touch ID is not available on this Mac".to_string())
            } else {
                let (ok, code) = can_evaluate(context);
                if ok {
                    Ok(())
                } else {
                    Err(format!("Touch ID is not available (error {code})"))
                }
            };
            if !context.is_null() {
                send!(context, c"release" -> ());
            }
            objc_autoreleasePoolPop(pool);
            answer
        }
    }

    pub fn verify(reason: &str) -> Outcome {
        let reason = CString::new(reason.replace('\0', " ")).unwrap_or_default();
        // SAFETY: the pool and the context live until the reply has been read; the block
        // and its sender live in Boxes the reply takes over, or are leaked on a timeout
        // so a late reply still writes into live memory.
        unsafe {
            let pool = objc_autoreleasePoolPush();
            let context = context();
            if context.is_null() {
                objc_autoreleasePoolPop(pool);
                return Outcome::Unavailable("Touch ID is not available on this Mac".to_string());
            }
            let (ok, code) = can_evaluate(context);
            if !ok {
                send!(context, c"release" -> ());
                objc_autoreleasePoolPop(pool);
                return crate::biometric::la_outcome(false, code);
            }
            let (sender, answers) = channel::<(bool, isize)>();
            let block = Box::new(Block {
                isa: &_NSConcreteGlobalBlock,
                flags: BLOCK_IS_GLOBAL,
                reserved: 0,
                invoke: reply,
                descriptor: &DESCRIPTOR,
                sender: Box::into_raw(Box::new(sender)) as *mut c_void,
            });
            let block = Box::into_raw(block);
            let text = send!(objc_getClass(c"NSString".as_ptr()),
                c"stringWithUTF8String:" -> Id, reason.as_ptr() => *const c_char);
            if text.is_null() {
                // A nil reason is an exception inside LocalAuthentication, not
                // an error answer; refuse before asking.
                drop(Box::from_raw((*block).sender as *mut Sender<(bool, isize)>));
                drop(Box::from_raw(block));
                send!(context, c"release" -> ());
                objc_autoreleasePoolPop(pool);
                return Outcome::Failed("Touch ID could not be asked".to_string());
            }
            send!(context, c"evaluatePolicy:localizedReason:reply:" -> (),
                POLICY => isize, text => Id, block => *mut Block);
            match answers.recv_timeout(PATIENCE) {
                Ok((success, code)) => {
                    send!(context, c"release" -> ());
                    objc_autoreleasePoolPop(pool);
                    // The reply took the sender; the block itself is ours again.
                    drop(Box::from_raw(block));
                    crate::biometric::la_outcome(success, code)
                }
                Err(_) => {
                    // The evaluation may still be in flight: the block, its
                    // sender, the context and the pool are all leaked, so a
                    // late reply writes into memory that is still there and
                    // the context it answers for still exists.
                    Outcome::Cancelled
                }
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn codes_map_to_outcomes() {
            assert!(crate::biometric::la_outcome(true, 0).is_verified());
            assert_eq!(crate::biometric::la_outcome(false, -2), Outcome::Cancelled);
            assert!(matches!(
                crate::biometric::la_outcome(false, -7),
                Outcome::Unavailable(_)
            ));
            assert!(matches!(
                crate::biometric::la_outcome(false, -1),
                Outcome::Failed(_)
            ));
        }
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod imp {
    use super::Outcome;

    const WHY: &str = "fingerprint verification is not supported on this OS yet";

    pub fn availability() -> Result<(), String> {
        Err(WHY.to_string())
    }

    pub fn verify(_reason: &str) -> Outcome {
        Outcome::Unavailable(WHY.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_verified_passes() {
        assert!(Outcome::Verified.is_verified());
        assert!(!Outcome::Cancelled.is_verified());
        assert!(!Outcome::Unavailable("x".into()).is_verified());
        assert!(!Outcome::Failed("x".into()).is_verified());
    }

    #[test]
    fn the_reason_is_one_bounded_line_and_never_empty() {
        assert_eq!(sanitize_reason(""), "Verify it's you");
        assert_eq!(sanitize_reason("  \n\0 "), "Verify it's you");
        assert_eq!(sanitize_reason(" open\nDiscord\0now "), "open Discord now");
        assert_eq!(sanitize_reason(&"x".repeat(500)).chars().count(), 200);
    }

    #[test]
    fn la_codes_map_to_outcomes() {
        assert!(la_outcome(true, 0).is_verified());
        assert_eq!(la_outcome(false, -2), Outcome::Cancelled);
        assert_eq!(la_outcome(false, -3), Outcome::Cancelled);
        assert_eq!(la_outcome(false, -9), Outcome::Cancelled);
        for code in [-5, -6, -7, -8, -1004] {
            assert!(
                matches!(la_outcome(false, code), Outcome::Unavailable(_)),
                "{code}"
            );
        }
        assert!(matches!(la_outcome(false, -1), Outcome::Failed(_)));
        assert!(matches!(la_outcome(false, -10), Outcome::Failed(_)));
    }

    #[cfg(not(any(windows, target_os = "macos")))]
    #[test]
    fn unsupported_os_says_so() {
        assert!(availability().is_err());
        assert!(matches!(verify("why"), Outcome::Unavailable(_)));
    }
}
