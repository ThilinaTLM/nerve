import { imageExplanationExtension } from "./manifest.js";

/** Entry of the sandbox bundle: registers the definition for the runtime library. */
(globalThis as { __nerveExtension?: unknown }).__nerveExtension =
  imageExplanationExtension;
