/**
 * The API of a panel extension. For reading only: do not copy or import this file.
 *
 * `index.ts` exports a function that Nerve calls once: `export default (nerve) => { ... }`.
 * It registers panels. `nerve.model` works in handlers, not while the file loads.
 */
export interface Nerve {
  /** `id`: lowercase letters, digits and hyphens, unique in the extension. */
  panel<S extends object>(id: string, panel: Panel<S>): void;
  model: {
    /**
     * Asks a model once and returns the text of its answer. It knows nothing of the
     * conversation or the project. Throws with a message for the user, for instance when the
     * provider is not signed in.
     */
    complete(request: {
      prompt: string;
      system?: string;
      /** What `ui.model` put into the state. Absent or null: Nerve's default model. */
      model?: ModelChoice | null;
      maxTokens?: number;
    }): Promise<string>;
  };
}

export interface Panel<S> {
  title: string;
  icon?: Icon;
  /** Plain data (objects, arrays, texts, numbers, booleans, null) with every key a `bind` names. */
  state?: S;
  /** Describes the panel for the current state. */
  render(ui: Ui, state: S): Component;
}

/** Runs with the state, which it changes in place. The part before the first `await` has 5 seconds. */
export type Handler<S = any> = (state: S) => void | Promise<void>;

/** `undefined`, `null`, `false` and `""` show nothing, so `condition && ui.text(...)` works. */
export type Child = Component | string | number | boolean | null | undefined | Child[];

/** What the functions of `ui` return. */
export interface Component {}

/** Every component takes `key`: give items of a list that changes their own, unique beside each other. */
export interface Keyed {
  key?: string;
}

/** Shows and changes the state key that `bind` names. */
export interface Field extends Keyed {
  bind: string;
  /** Runs after the change is in the state. For text, when typing pauses. */
  onChange?: Handler;
}

export interface Ui {
  // Layout
  /** Below each other. */
  column(children: Child[]): Component;
  /** Beside each other; wraps when the panel is narrow. */
  row(children: Child[]): Component;

  // Text
  text(text: string | number, props?: { role?: "body" | "caption" | "heading"; tone?: Tone } & Keyed): Component;
  heading(text: string, props?: { tone?: Tone } & Keyed): Component;
  /** Also for lists, tables and code. */
  markdown(text: string, props?: Keyed): Component;

  // Actions
  button(
    props: {
      label: string;
      onClick: Handler;
      icon?: Icon;
      /** Default "filled": the panel's main action. */
      style?: "filled" | "outlined" | "subtle";
      disabled?: boolean;
      /** Shows a spinner and refuses clicks. */
      busy?: boolean;
    } & Keyed,
  ): Component;
  /** `label` is its tooltip. */
  iconButton(props: { label: string; icon: Icon; onClick: Handler; disabled?: boolean } & Keyed): Component;
  /** An icon button that copies `text`. */
  copy(text: string, props?: Keyed): Component;

  // Fields
  /** One line. `onSubmit` runs on Enter. The state holds a text. */
  input(props: { label?: string; placeholder?: string; onSubmit?: Handler } & Field): Component;
  /** `lines`: its height, 1 to 40, default 4. `onSubmit` runs on Ctrl+Enter. The state holds a text. */
  textarea(props: { label?: string; placeholder?: string; lines?: number; onSubmit?: Handler } & Field): Component;
  /** A dropdown. `label` is read aloud, not shown. The state holds the value of an option. */
  select(props: { label?: string; options: Options } & Field): Component;
  /** All options side by side, for two to four short ones. Otherwise as `select`. */
  segmented(props: { label?: string; options: Options } & Field): Component;
  /**
   * Nerve's model picker, with search and reasoning level. The state holds a `ModelChoice`, or
   * null for Nerve's default model. `models`: "scoped" (default) offers the models the user
   * picked for the composer, "all" every model of the providers they set up.
   */
  model(props: { label?: string; models?: "scoped" | "all" } & Field): Component;
  /** The state holds a boolean. */
  switch(props: { label?: string; description?: string } & Field): Component;

  // Feedback
  /** A box for an error, a warning or a result. */
  callout(props: { title: string; text?: string; tone?: Tone } & Keyed): Component;
  /** Centred, for a panel or list with nothing in it. */
  empty(props: { title: string; text?: string; icon?: Icon } & Keyed): Component;
  spinner(props?: { label?: string } & Keyed): Component;
}

/** Values with their labels, `{ short: "Short" }`, or a list. */
export type Options = Record<string, string> | Array<string | { value: string; label: string }>;

export interface ModelChoice {
  provider: string;
  modelId: string;
  reasoningLevel?: "off" | "minimal" | "low" | "medium" | "high" | "xhigh" | "max";
}

export type Tone = "neutral" | "brand" | "info" | "success" | "warning" | "destructive";

/** The Lucide icons that Nerve has and that suit a panel. Another name shows a generic icon. */
export type Icon =
  | "activity"
  | "archive"
  | "bell"
  | "book-open"
  | "bot"
  | "brain"
  | "check"
  | "clipboard-list"
  | "clock"
  | "cloud"
  | "code"
  | "copy"
  | "diff"
  | "download"
  | "eye"
  | "file-text"
  | "film"
  | "flame"
  | "folder"
  | "gauge"
  | "git-branch"
  | "globe"
  | "hammer"
  | "history"
  | "image"
  | "inbox"
  | "info"
  | "key-round"
  | "layers"
  | "library"
  | "lightbulb"
  | "link"
  | "list"
  | "list-checks"
  | "lock"
  | "message-square"
  | "mic"
  | "music"
  | "network"
  | "notebook-pen"
  | "package"
  | "palette"
  | "pencil"
  | "play"
  | "plus"
  | "refresh-cw"
  | "rocket"
  | "save"
  | "scan"
  | "search"
  | "send"
  | "server"
  | "settings"
  | "shield-check"
  | "sliders-horizontal"
  | "sparkles"
  | "square"
  | "star"
  | "tag"
  | "terminal"
  | "timer"
  | "trash-2"
  | "undo-2"
  | "user"
  | "users"
  | "volume-2"
  | "wrench"
  | "x"
  | "zap";
