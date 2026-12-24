export interface StudioOptions {
  /** Id of the canvas (default "canvas"). */
  canvas?: string;
  /** Where the LDraw library is served from (default "/ldraw"). */
  ldraw?: string;
  /** List for the search box: `ldraw-parts.txt`, or `ldraw-index.txt` for a part. */
  index?: string;
  /** A model to open (a part when `part` is true). */
  model?: string;
  /** Open the part editor on `model` (none: a new part). */
  part?: boolean;
  /** "en" (default) or "fr". */
  lang?: 'en' | 'fr';
  mode?: 'viewer' | 'edit' | 'notice';
  /** A scene file saved by the studio. */
  scene?: string;
  /** A setting (sky, ground, lights). */
  stage?: string;
  /** A file to review the model against. */
  compare?: string;
}

export function startStudio(options?: StudioOptions): Promise<void>;
export function togglePerf(on?: boolean): boolean;
