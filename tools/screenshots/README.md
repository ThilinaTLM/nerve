# Product screenshots

Takes the screenshots of the website from the native client. Run it from the repository root:

```sh
python3 tools/screenshots                 # every scene, in both themes, into website/src/assets/screenshots
python3 tools/screenshots git files       # only these scenes
python3 tools/screenshots --draft git     # into target/screenshots, website/ stays as it is
python3 tools/screenshots --no-build git  # with the binaries that are in target/debug
```

It needs what the native driver needs (see the `nerve-qa` skill; Linux, Xvfb), and `openssl`. It uses no display of yours, no account and no Nerve home of yours. Only one run at a time: the demo always lives in `/tmp/nerve-demo`, because that path is visible in the images.

## When to run it

- After a change that is visible in the images: layout, theme, icons, the composer, the transcript, a side panel.
- When a page needs a new image.

Take all scenes after a change that shows everywhere, so that the set stays consistent. For a change to one panel, name its scenes.

## Before you commit

1. Open every new image, light and dark. The tool notices a scene that got stuck and private data in the accessibility tree; it cannot notice an image that is wrong, empty or ugly.
2. Compare the alt text and the "What to notice" caption with the new image: `git grep -n '<scene>-light.webp' -- website README.md` finds the pages.
3. The picture of the root `README.md` is made from `desktop/conversation`, `desktop/pull-request` and `mobile/conversation`. If one of them changed, run `tools/readme-art/render.py`.
4. Run `cargo xtask check website`.

A scene that fails stops the publishing of all of them. Its last state is in `target/screenshots`.

## How it works

| File               | Content                                                                                             |
| ------------------ | --------------------------------------------------------------------------------------------------- |
| `projects.py`      | The invented projects: repositories, branches, uncommitted changes, launches                        |
| `conversations.py` | The conversations: prompts, the model's answers and tool calls, how each ends, how old it is        |
| `internet.py`      | A local proxy that answers for Anthropic, GitHub and Atlassian, so that nothing leaves the machine  |
| `server.py`        | Starts `nerve-server` on a new home, holds the conversations with it, then moves them into the past |
| `scenes.py`        | What each image shows and the clicks that lead there                                                |

The server and the client are the real ones, unchanged. Conversations, tool results and pull requests go through the normal code, so the demo data cannot fall behind the storage format. The dates of conversations are the exception: `server.py` changes them in the database, because a demo in which everything happened a minute ago looks wrong. A change to the event tables can need a change there.

## Add or change a scene

1. Start the demo and leave it running: `python3 tools/screenshots --serve`.
2. When it prints `demo ready`, open a client with the driver and find the steps:

   ```sh
   uidriver=.nerve/skills/nerve-qa/scripts/uidriver.py
   python3 $uidriver start --home /tmp/nerve-demo/home --size 1440x900 --scale 2 --light
   python3 $uidriver tree
   python3 $uidriver click 'button=Changes'
   python3 $uidriver shot /tmp/scene.png
   python3 $uidriver stop
   ```

3. Write the steps as a function in `scenes.py`. The path given to `@scene` is the path of the image. End with a `wait` for something that only the finished screen has.
4. Run it with `--draft` and look at the image.
5. Use the image on a page through `website/src/components/docs/DocsScreenshot.astro`.

Rules:

- Do not rename a scene without its consumers: the file name is part of the website's imports.
- Every prompt in `conversations.py` is unique, because the model's answers are found by it.
- Invent all data. Addresses end in `.example`.
- Coordinates (`"295,635"`) are only for things that have no accessibility node. They break when the layout moves: `files` and `quote` use them, so look at those two first after a layout change.
