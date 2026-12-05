import {
  packDefinitionSchema,
  type PackDefinition,
  type PackPlatform,
} from "./packs.js";

/**
 * The packs this release can install. Nothing outside this list is ever
 * downloaded. Every file is pinned by URL, size and sha256.
 *
 * Refreshing a pin: change the version or revision, then recompute each
 * artifact's size and sha256.
 * - Hugging Face files: `GET https://huggingface.co/api/models/<repo>/tree/<commit>/<dir>`
 *   returns `size` and `lfs.oid` (the sha256) per file. URLs must contain the
 *   commit sha, never `main`.
 * - Parakeet files without an `lfs` entry (`vocab.txt`) are small git files:
 *   download the pinned URL and hash it.
 * - ONNX Runtime: `GET https://pypi.org/pypi/onnxruntime/<version>/json` lists
 *   each wheel's URL, size and sha256. `entry` is the shared library inside
 *   the wheel (a zip), `onnxruntime/capi/...`.
 *
 * ONNX Runtime comes from Microsoft's official `onnxruntime` CPU wheels on
 * PyPI: they carry the same standalone C API library as the release archives
 * and are smaller. Any cp3xx wheel works; the library does not depend on
 * Python. 1.31.0 is the release `ort` 2.0.0-rc.15 targets. There is no macOS
 * x64 build; the macOS wheel needs macOS 14 and the Linux wheels glibc 2.28.
 */

export const ONNXRUNTIME_VERSION = "1.31.0";
export const KOKORO_REVISION = "1939ad2a8e416c0acfeecc08a694d14ef25f2231";
export const PARAKEET_110M_REVISION =
  "40cd0e28e787fc8a2635abf5258e0f886b5304a9";
export const PARAKEET_V3_REVISION = "8f23f0c03c8761650bdb5b40aaf3e40d2c15f1ce";

const PYPI_FILES = "https://files.pythonhosted.org/packages";

function runtimeVariant(
  platform: PackPlatform,
  wheel: string,
  sha256: string,
  size: number,
  library: string,
) {
  return {
    platform,
    library,
    files: [
      {
        path: library,
        url: `${PYPI_FILES}/${wheel}`,
        sha256,
        size,
        extract: {
          format: "zip" as const,
          entry: `onnxruntime/capi/${library}`,
        },
      },
    ],
  };
}

function kokoroFile(
  path: string,
  repoPath: string,
  sha256: string,
  size: number,
) {
  return {
    path,
    url: `https://huggingface.co/onnx-community/Kokoro-82M-v1.0-ONNX/resolve/${KOKORO_REVISION}/${repoPath}`,
    sha256,
    size,
  };
}

function parakeetFile(
  repo: string,
  revision: string,
  path: string,
  sha256: string,
  size: number,
) {
  return {
    path,
    url: `https://huggingface.co/${repo}/resolve/${revision}/${path}`,
    sha256,
    size,
  };
}

const PARAKEET_110M_REPO = "OpenVoiceOS/nvidia-parakeet-tdt_ctc-110m-onnx";
const PARAKEET_V3_REPO = "istupakov/parakeet-tdt-0.6b-v3-onnx";

const parakeet110m: PackDefinition = {
  id: "parakeet-tdt-110m-en",
  kind: "transcription-model",
  version: "1.0",
  title: "Parakeet TDT 110M (English)",
  description:
    "NVIDIA's small, fast English speech-to-text model with punctuation and capitals. Runs on this computer and uses about 0.7 GB of memory while loaded.",
  license: "CC-BY-4.0",
  source: `huggingface.co/${PARAKEET_110M_REPO}`,
  requires: ["onnxruntime"],
  transcription: {
    engine: "parakeet-tdt",
    files: {
      encoder: "encoder-model.int8.onnx",
      decoderJoint: "decoder_joint-model.int8.onnx",
      preprocessor: "nemo80.onnx",
      vocab: "vocab.txt",
    },
    languages: ["en"],
  },
  variants: [
    {
      platform: "any",
      files: [
        parakeetFile(
          PARAKEET_110M_REPO,
          PARAKEET_110M_REVISION,
          "encoder-model.int8.onnx",
          "5a7f8c7dcba5b224b967b7b42ce4f1c84e91bc623d0cc76d954c6e0317f1325e",
          131112569,
        ),
        parakeetFile(
          PARAKEET_110M_REPO,
          PARAKEET_110M_REVISION,
          "decoder_joint-model.int8.onnx",
          "e1b261a5888667e38d8f700d55ea51171117e14b1e2ee5ebd22f2957dc4fe4c8",
          5367901,
        ),
        parakeetFile(
          PARAKEET_110M_REPO,
          PARAKEET_110M_REVISION,
          "vocab.txt",
          "450e56bd2f036fe5b6aa821865838cc5aa9d8b0106134ce9a9ba0664abe6cd10",
          9953,
        ),
        // The repository ships no preprocessor for 80 mel features; this is
        // the one of the MIT-licensed `onnx-asr` 0.12.0 wheel.
        {
          path: "nemo80.onnx",
          url: `${PYPI_FILES}/6a/60/2fa469a2ee674c35ab48821a1039762ae7b9d0b88188ac1012e779477f76/onnx_asr-0.12.0-py3-none-any.whl`,
          sha256:
            "5e7ceca454609819ea7833f61e2302e0c8f6ece4f8a78b66c5daba53cb51de4a",
          size: 3980006,
          extract: {
            format: "zip",
            entry: "onnx_asr/preprocessors/data/nemo80.onnx",
          },
        },
      ],
    },
  ],
};

const parakeetV3: PackDefinition = {
  id: "parakeet-tdt-0.6b-v3",
  kind: "transcription-model",
  version: "1.0",
  title: "Parakeet TDT 0.6B v3 (25 languages)",
  description:
    "NVIDIA's most accurate speech-to-text model; detects 25 European languages by itself. Runs on this computer and uses about 1.6 GB of memory while loaded.",
  license: "CC-BY-4.0",
  source: `huggingface.co/${PARAKEET_V3_REPO}`,
  requires: ["onnxruntime"],
  transcription: {
    engine: "parakeet-tdt",
    files: {
      encoder: "encoder-model.int8.onnx",
      decoderJoint: "decoder_joint-model.int8.onnx",
      preprocessor: "nemo128.onnx",
      vocab: "vocab.txt",
    },
    languages: [
      "bg",
      "hr",
      "cs",
      "da",
      "nl",
      "en",
      "et",
      "fi",
      "fr",
      "de",
      "el",
      "hu",
      "it",
      "lv",
      "lt",
      "mt",
      "pl",
      "pt",
      "ro",
      "sk",
      "sl",
      "es",
      "sv",
      "ru",
      "uk",
    ],
  },
  variants: [
    {
      platform: "any",
      files: [
        parakeetFile(
          PARAKEET_V3_REPO,
          PARAKEET_V3_REVISION,
          "encoder-model.int8.onnx",
          "6139d2fa7e1b086097b277c7149725edbab89cc7c7ae64b23c741be4055aff09",
          652183999,
        ),
        parakeetFile(
          PARAKEET_V3_REPO,
          PARAKEET_V3_REVISION,
          "decoder_joint-model.int8.onnx",
          "eea7483ee3d1a30375daedc8ed83e3960c91b098812127a0d99d1c8977667a70",
          18202004,
        ),
        parakeetFile(
          PARAKEET_V3_REPO,
          PARAKEET_V3_REVISION,
          "nemo128.onnx",
          "a9fde1486ebfcc08f328d75ad4610c67835fea58c73ba57e3209a6f6cf019e9f",
          139764,
        ),
        parakeetFile(
          PARAKEET_V3_REPO,
          PARAKEET_V3_REVISION,
          "vocab.txt",
          "d58544679ea4bc6ac563d1f545eb7d474bd6cfa467f0a6e2c1dc1c7d37e3c35d",
          93939,
        ),
      ],
    },
  ],
};

const onnxruntime: PackDefinition = {
  id: "onnxruntime",
  kind: "runtime",
  version: ONNXRUNTIME_VERSION,
  title: "ONNX Runtime",
  description:
    "Microsoft's inference runtime, which runs speech models on the CPU.",
  license: "MIT",
  source: "pypi.org/project/onnxruntime",
  requires: [],
  variants: [
    runtimeVariant(
      "linux-x64",
      "6c/44/1e9e762b95b7da0a8424913a1ed7c38cdaf88624a3c41ddba24ebac88bc9/onnxruntime-1.31.0-cp312-cp312-manylinux_2_28_x86_64.whl",
      "5e129d6c56abd53e659cb70f00a108d6824086470ff99c2e47a82e5786563db3",
      23760984,
      "libonnxruntime.so.1.31.0",
    ),
    runtimeVariant(
      "linux-arm64",
      "53/1a/561b43ca1536d9e81d1785bb8a1a260a9e314ef6d04976ba0411c652bda1/onnxruntime-1.31.0-cp312-cp312-manylinux_2_28_aarch64.whl",
      "35758d7606d578ec5b9d65f6e8a1f488013194c3f6097038a3223cb26d35ef9a",
      21420804,
      "libonnxruntime.so.1.31.0",
    ),
    runtimeVariant(
      "darwin-arm64",
      "b3/bd/2ac094311163b803e3626c3937461d6900934bd56cca7601f6150ff860c3/onnxruntime-1.31.0-cp312-cp312-macosx_14_0_arm64.whl",
      "aaab9b3af536b06ca27ab5e35e3d429c97457ce76cf298af103f687e8b9975c0",
      20882054,
      "libonnxruntime.1.31.0.dylib",
    ),
    runtimeVariant(
      "win32-x64",
      "be/ed/b12cea136ccd7b03d924f46b8393faf7ceac21115c0c50e729faa248cf23/onnxruntime-1.31.0-cp312-cp312-win_amd64.whl",
      "09d56445c1753e66e0912de69d3f0184016ad9a191dcd6925bf5dd570d2bfbe5",
      14888841,
      "onnxruntime.dll",
    ),
    runtimeVariant(
      "win32-arm64",
      "02/ad/37bbc51dcb5cd105c5b2fe98f122b23e90171c2719516964edc65bb1d4cc/onnxruntime-1.31.0-cp312-cp312-win_arm64.whl",
      "5c54a0eb7b2b4eef3eb9dcfaf82f5ce880db07288dc309574f6657e9da5cc754",
      14740604,
      "onnxruntime.dll",
    ),
  ],
};

const kokoroVoices: NonNullable<PackDefinition["speech"]>["voices"] = [
  {
    id: "af",
    label: "Default",
    language: "en-US",
    gender: "female",
  },
  {
    id: "af_alloy",
    label: "Alloy",
    language: "en-US",
    gender: "female",
  },
  {
    id: "af_aoede",
    label: "Aoede",
    language: "en-US",
    gender: "female",
  },
  {
    id: "af_bella",
    label: "Bella",
    language: "en-US",
    gender: "female",
  },
  {
    id: "af_heart",
    label: "Heart",
    language: "en-US",
    gender: "female",
  },
  {
    id: "af_jessica",
    label: "Jessica",
    language: "en-US",
    gender: "female",
  },
  {
    id: "af_kore",
    label: "Kore",
    language: "en-US",
    gender: "female",
  },
  {
    id: "af_nicole",
    label: "Nicole",
    language: "en-US",
    gender: "female",
  },
  {
    id: "af_nova",
    label: "Nova",
    language: "en-US",
    gender: "female",
  },
  {
    id: "af_river",
    label: "River",
    language: "en-US",
    gender: "female",
  },
  {
    id: "af_sarah",
    label: "Sarah",
    language: "en-US",
    gender: "female",
  },
  {
    id: "af_sky",
    label: "Sky",
    language: "en-US",
    gender: "female",
  },
  {
    id: "am_adam",
    label: "Adam",
    language: "en-US",
    gender: "male",
  },
  {
    id: "am_echo",
    label: "Echo",
    language: "en-US",
    gender: "male",
  },
  {
    id: "am_eric",
    label: "Eric",
    language: "en-US",
    gender: "male",
  },
  {
    id: "am_fenrir",
    label: "Fenrir",
    language: "en-US",
    gender: "male",
  },
  {
    id: "am_liam",
    label: "Liam",
    language: "en-US",
    gender: "male",
  },
  {
    id: "am_michael",
    label: "Michael",
    language: "en-US",
    gender: "male",
  },
  {
    id: "am_onyx",
    label: "Onyx",
    language: "en-US",
    gender: "male",
  },
  {
    id: "am_puck",
    label: "Puck",
    language: "en-US",
    gender: "male",
  },
  {
    id: "am_santa",
    label: "Santa",
    language: "en-US",
    gender: "male",
  },
  {
    id: "bf_alice",
    label: "Alice",
    language: "en-GB",
    gender: "female",
  },
  {
    id: "bf_emma",
    label: "Emma",
    language: "en-GB",
    gender: "female",
  },
  {
    id: "bf_isabella",
    label: "Isabella",
    language: "en-GB",
    gender: "female",
  },
  {
    id: "bf_lily",
    label: "Lily",
    language: "en-GB",
    gender: "female",
  },
  {
    id: "bm_daniel",
    label: "Daniel",
    language: "en-GB",
    gender: "male",
  },
  {
    id: "bm_fable",
    label: "Fable",
    language: "en-GB",
    gender: "male",
  },
  {
    id: "bm_george",
    label: "George",
    language: "en-GB",
    gender: "male",
  },
  {
    id: "bm_lewis",
    label: "Lewis",
    language: "en-GB",
    gender: "male",
  },
];

const kokoroV1En: PackDefinition = {
  id: "kokoro-v1-en",
  kind: "speech-model",
  version: "1.0",
  title: "Kokoro v1.0 (English)",
  description:
    "Natural-sounding English voices that run on this computer. US and British accents.",
  license: "Apache-2.0",
  source: "huggingface.co/onnx-community/Kokoro-82M-v1.0-ONNX",
  requires: ["onnxruntime"],
  speech: {
    engine: "kokoro",
    sampleRate: 24000,
    model: "model_quantized.onnx",
    voicesDir: "voices",
    voices: kokoroVoices,
    defaultVoice: "af_heart",
  },
  variants: [
    {
      platform: "any",
      files: [
        kokoroFile(
          "model_quantized.onnx",
          "onnx/model_quantized.onnx",
          "fbae9257e1e05ffc727e951ef9b9c98418e6d79f1c9b6b13bd59f5c9028a1478",
          92361116,
        ),
        kokoroFile(
          "voices/af.bin",
          "voices/af.bin",
          "a4f11d9d055a12bfa0db2668a3e4f0ef8fd1f1ccca69494479718e44dbf9e41a",
          524288,
        ),
        kokoroFile(
          "voices/af_alloy.bin",
          "voices/af_alloy.bin",
          "c4a6b876047fd7fb472edf4ebd63cfac7c3b958a7cae7c106e8f038ca6308c45",
          522240,
        ),
        kokoroFile(
          "voices/af_aoede.bin",
          "voices/af_aoede.bin",
          "4a004c33430762e2461eedb2013fad808ef4ab3121f5300f554476caf58d8361",
          522240,
        ),
        kokoroFile(
          "voices/af_bella.bin",
          "voices/af_bella.bin",
          "f69d836209b78eb8c66e75e3cda491e26ea838a3674257e9d4e5703cbaf55c8b",
          522240,
        ),
        kokoroFile(
          "voices/af_heart.bin",
          "voices/af_heart.bin",
          "d583ccff3cdca2f7fae535cb998ac07e9fcb90f09737b9a41fa2734ec44a8f0b",
          522240,
        ),
        kokoroFile(
          "voices/af_jessica.bin",
          "voices/af_jessica.bin",
          "a240a5e3c15b43563d6e923bdca8ef5613a23471d9b77653694012435df23bd8",
          522240,
        ),
        kokoroFile(
          "voices/af_kore.bin",
          "voices/af_kore.bin",
          "9be5221b6a941c04b561959b8ff0b06e809444dcc4ab7e75a7b23606f691819e",
          522240,
        ),
        kokoroFile(
          "voices/af_nicole.bin",
          "voices/af_nicole.bin",
          "cd2191ab31b914ed7b318416b0e4440fdf392ddad9106a060819aa600a64f59a",
          522240,
        ),
        kokoroFile(
          "voices/af_nova.bin",
          "voices/af_nova.bin",
          "18778272caa0d0eebaea251c35fd635f038434f9eee5e691d02a174bd328414f",
          522240,
        ),
        kokoroFile(
          "voices/af_river.bin",
          "voices/af_river.bin",
          "00a2bcf82b1d86e8f19902ede58c65ccf6c0e43b44b7d74fad54e5d8933c9c30",
          522240,
        ),
        kokoroFile(
          "voices/af_sarah.bin",
          "voices/af_sarah.bin",
          "4409fbc125afabacc615d94db5398d847006a737b0247d6892b7a9a0007a2f0a",
          522240,
        ),
        kokoroFile(
          "voices/af_sky.bin",
          "voices/af_sky.bin",
          "4435255c9744f3f31659e0d714ab7689bf65d9e77ec1cce060f083912614f0b9",
          522240,
        ),
        kokoroFile(
          "voices/am_adam.bin",
          "voices/am_adam.bin",
          "162b035ed91cfc48b6046982184c645f72edcdd1b82843347f605d7bf7b15716",
          522240,
        ),
        kokoroFile(
          "voices/am_echo.bin",
          "voices/am_echo.bin",
          "3968b92c3c4cd1c4416dbded36c13eaa388a90d5788d02a13e4d781f5f8cf3c3",
          522240,
        ),
        kokoroFile(
          "voices/am_eric.bin",
          "voices/am_eric.bin",
          "e8b5be17edd1e3636901ce7598baafe2dc8dd8ff707a0c23bf9e461add7e2832",
          522240,
        ),
        kokoroFile(
          "voices/am_fenrir.bin",
          "voices/am_fenrir.bin",
          "c27989f741f7ee34d273a39d8a595cc0837d35f5ced9a29b7cc162614616df43",
          522240,
        ),
        kokoroFile(
          "voices/am_liam.bin",
          "voices/am_liam.bin",
          "52403be32fd047c6a44517cb0bcd6b134f2a18baa73e70ef41651e0eab921ade",
          522240,
        ),
        kokoroFile(
          "voices/am_michael.bin",
          "voices/am_michael.bin",
          "1d1f21dd8da39c30705cd4c75d039d265e9bc4a2a93ed09bc9e1b1225eb95ba1",
          522240,
        ),
        kokoroFile(
          "voices/am_onyx.bin",
          "voices/am_onyx.bin",
          "da5d135b424164916d75a68ffb4c2abce3d7d5ccc82dd1ee6cf447ce286145e6",
          522240,
        ),
        kokoroFile(
          "voices/am_puck.bin",
          "voices/am_puck.bin",
          "fcf73c989033e9233e0b98713eca600c8c74dcc1614b37009d5450ff4a2274a0",
          522240,
        ),
        kokoroFile(
          "voices/am_santa.bin",
          "voices/am_santa.bin",
          "61150cf726ab6c5ed7a99f90a304f91f5a72c00c592e89ec94e5df11c319227a",
          522240,
        ),
        kokoroFile(
          "voices/bf_alice.bin",
          "voices/bf_alice.bin",
          "08afa6ba24da61ea5e8efa139e5aadc938d83f0a6da5a900adaf763ac1da5573",
          522240,
        ),
        kokoroFile(
          "voices/bf_emma.bin",
          "voices/bf_emma.bin",
          "669fe0647f9dd04fcab92f1439a40eeb4c8b4ab1f82e4996fe3d918ce4a63b73",
          522240,
        ),
        kokoroFile(
          "voices/bf_isabella.bin",
          "voices/bf_isabella.bin",
          "3754352c4aaa46d17f27654ab7518d65b62ad6163a0f55a5f4330c2da2c4e94f",
          522240,
        ),
        kokoroFile(
          "voices/bf_lily.bin",
          "voices/bf_lily.bin",
          "5e0ee32ebe64a467124976b14e69590746f1c4ce41a12b587a50c862edfea335",
          522240,
        ),
        kokoroFile(
          "voices/bm_daniel.bin",
          "voices/bm_daniel.bin",
          "6b3194bbceffb746733cbc22c8f593dd44e401a71d53895a2dca891bc595a1e8",
          522240,
        ),
        kokoroFile(
          "voices/bm_fable.bin",
          "voices/bm_fable.bin",
          "f889083196807b4adb15e9204252165f503b8d33d3982e681c52443c49d798f1",
          522240,
        ),
        kokoroFile(
          "voices/bm_george.bin",
          "voices/bm_george.bin",
          "c4b235a4c1f2cd3b939fed08b899ce9385638b763f7b73a59616c4fc9bd6c9bc",
          522240,
        ),
        kokoroFile(
          "voices/bm_lewis.bin",
          "voices/bm_lewis.bin",
          "b8f671cef828c30e66fdf0b0756a76bba58f6bb3398cbbf27058642acbcedb97",
          522240,
        ),
      ],
    },
  ],
};

export const packCatalog: readonly PackDefinition[] = [
  onnxruntime,
  kokoroV1En,
  parakeet110m,
  parakeetV3,
].map((pack) => packDefinitionSchema.parse(pack));
