---
title: Images and voice
description: Paste images, get image descriptions from text-only models, generate images, dictate prompts, and hear replies read aloud.
sidebar:
  order: 3
---

Show the agent an image, have it generate one, dictate a prompt instead of typing, or listen to a reply.

## Paste an image

Copy an image and paste it into the composer with `Mod+V`. Nerve saves a temporary copy on your computer and inserts its path at the cursor. PNG, JPEG, GIF, WebP, SVG, BMP, TIFF, and AVIF images work. A model that accepts images can then read it. Before sending, Nerve resizes or re-encodes images to fit the limits of your model's provider; an image that can't be prepared is replaced by a short text note instead of failing the run.

The copy is temporary, not a project attachment. To refer to a file that already exists, drop it onto the desktop composer or write its path. See [Write prompts](/guides/composer/#drop-files-and-folders).

## Use images with a text-only model

If your main model can't read images, turn on the **Image explanation** extension in **Settings → Extensions** (it is off by default). Choose an image-capable model and a thinking level, then turn it on for your user settings or a project. The agent can then use `explain_image` to ask that model to describe a JPEG, PNG, GIF, or WebP image (up to 20 MiB, with an optional focus prompt) and use the answer. If the model or its credentials are removed, the tool is unavailable until you choose another.

The image is sent to the model you choose for this tool. To keep images on your machine, point it at a local vision model through a compatible custom provider. Its usage and billing are separate from your main model's.

## Generate an image

Turn on **Image generation** in **Settings → Extensions** and choose a backend, model, and output defaults. The agent then generates images from a [Quick script](/guides/quick-script/), and the finished image is saved as a conversation file the agent can use or show you.

The OpenAI Codex provider uses your ChatGPT subscription's image access and limits, not API billing. Availability and options can vary by account.

## Dictate a prompt

1. Select the microphone in the composer, or use its [keyboard shortcut](/reference/shortcuts/).
2. Speak. A recording chip marks where the text will land.
3. Stop recording. The transcript replaces the chip, and nothing is sent until you press send.

You can also dictate an answer to an agent's question, or use **Quote and dictate** on selected text. Cancel a recording with `Escape` or by right-clicking it.

Dictation is off until you switch it on in **Settings → App → Dictation**. Until it's ready, the microphone opens that page instead of recording, and its tooltip says what's missing.

After updating from an earlier version, dictation is off until you switch it on again, even if it worked before. Select the microphone, or open **Settings → App → Dictation**, and turn it on.

### Choose a model

The **Model** list has two groups. **Automatic**, the default, uses ChatGPT when you're signed in and otherwise a model on this computer; the list shows which one it uses now. Pick a model to always use that one.

- **ChatGPT** models upload the audio to ChatGPT for transcription. They need a ChatGPT (OpenAI Codex) sign-in; a plain OpenAI API key isn't enough. See [Connect a model](/start/providers/).
- **On this computer** models run on the computer running Nerve, work offline and never send audio anywhere. Select **Download** on a model; Nerve also downloads the ONNX Runtime it needs, and turns dictation on when the download finishes.

| Model on this computer | Languages    | Download | Memory while loaded |
| ---------------------- | ------------ | -------- | ------------------- |
| Parakeet 110M          | English only | ~137 MB  | ~0.7 GB             |
| Parakeet 0.6B v3       | 25 languages | ~670 MB  | ~1.6 GB             |

110M is small and fast; v3 is the most accurate and the one to use for other languages. Both add punctuation and capitals. The model loads on your first dictation, stays in memory while you keep dictating, and unloads after 5 idle minutes. **Unload** on the model's row frees the memory sooner. Downloaded models are licensed CC-BY-4.0.

**Languages** and **Vocabulary** are hints. ChatGPT models use both. Models on this computer detect the language themselves and use your vocabulary to fix near misses in the transcript, such as `nerve kit` becoming `NerveKit`. If one transcription is still running, another recording waits and retries on its own.

## Read a reply aloud

Read aloud speaks an assistant reply or a Markdown document with a speech model that runs on the computer running Nerve. It's free, and the text never leaves that machine.

1. Open **Settings → App → Read aloud** and select **Download** on the model. Nerve downloads the Kokoro English model and the ONNX Runtime it needs (about 130 MB in total) into the `packs` folder of your Nerve home, and turns read aloud on when the download finishes. The switch next to the page title turns it off and on again once the model is there.
2. Pick a voice and a speed. **Preview** plays a short sample. **Highlight while reading** marks the sentence being read.
3. Select the speaker button under a reply, or right-click the reply and choose **Read aloud**. With text selected, only the selection is read. Select the button again, choose **Stop reading**, or press `Escape` to stop.

On a phone, the speaker button appears once read aloud is turned on in desktop settings. Deleting the model turns read aloud off.

The bottom-right toolbar of a Markdown preview has **Scroll to top** and **Scroll to bottom**. To hear the file, select its speaker, which starts at the first paragraph on screen, or right-click a paragraph and choose **Read from here** (or **Read selection** with text selected). While it reads, the bar has previous and next paragraph, pause, speed and stop. The preview scrolls along with the reading; scroll away yourself and the bar offers **Back to reading**. Reading continues when you switch tabs (the file's tab shows that it's reading), and stops when you close the tab or the document changes. Long documents have no length limit.

Replies are made speakable first, the way a person would explain them: code blocks, diagrams and commands are pointed at instead of read ("There's a short Python example on screen", "run the command shown"), a small table is summed up and walked row by row ("The table lists power for each type. Steam: coal.") while a larger one is described, and code names such as `getUserName` are read as words. Playback starts after the first sentence, and audio plays on the device you're using, including your phone over remote access.

The model loads on first use (about a second), uses a few hundred MB of memory while loaded, and unloads after 5 idle minutes. **Unload** on the Read aloud page frees it sooner. Read aloud speaks English and isn't available on Intel Macs.

## Good to know

- Recordings can be up to 8 minutes and 25 MB. Nerve retries a failed upload up to three times.
- Audio isn't saved in the conversation. Only the transcript text is.
- The microphone appears only where voice is supported.

:::caution
Image explanation and image generation can send image data to a remote provider. Check the model you chose before using sensitive images.
:::

## Next steps

- [Write prompts](/guides/composer/)
- [Extensions](/integrations/extensions/)
- [Usage and limits](/models/usage/)
- [Troubleshoot providers](/troubleshooting/providers/)
