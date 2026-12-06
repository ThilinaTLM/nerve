import type { NativeArchiveBinding } from "../archive/binding.js";
import type { NativeFilesBinding } from "../files/binding.js";
import type { NativeGitBinding } from "../git/binding.js";
import type { NativeImageBinding } from "../image/binding.js";
import type { NativeMonitorBinding } from "../monitor/binding.js";
import type { NativeProcessBinding } from "../process/binding.js";
import type { NativeSandboxBinding } from "../sandbox/binding.js";
import type { NativeSearchBinding } from "../search/binding.js";
import type { NativeSpeechBinding } from "../speech/binding.js";
import type { NativeTranscriptionBinding } from "../transcription/binding.js";

export interface NativeBinding
  extends
    NativeArchiveBinding,
    NativeFilesBinding,
    NativeGitBinding,
    NativeImageBinding,
    NativeMonitorBinding,
    NativeProcessBinding,
    NativeSandboxBinding,
    NativeSearchBinding,
    NativeSpeechBinding,
    NativeTranscriptionBinding {
  runtimeCapabilities(): { platform: string; capabilities: string[] };
}
