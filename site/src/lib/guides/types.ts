import type { Block } from "../richtext.ts";

/** A guide's blocks: the wiki's. */
export type GuideBlock = Block;

export interface GuideSection {
  title: string;
  howto?: boolean;
  blocks: GuideBlock[];
}

export interface Guide {
  slug: string;
  title: string;
  description: string;
  lead: string;
  sections: GuideSection[];
  questions: { q: string; a: string }[];
}
