# 大肥鱼桌宠动作素材出处（vlln/whale-girl）

The 15 whale-girl state sheets in this folder (`idle`, `working`, `celebrate`,
`error`, `disappointed`, `joy`, `eat`, `play`, `drag`, `walk`, `sleep`, `wake`,
`welcome`, `think`, `wait`) come from the open-source DeepSeek Harness plugin:

- Repository: https://github.com/vlln/whale-girl
- Author / copyright: Sam Gao (vlln), 2026
- License: MIT (see `LICENSE` in this folder; the upstream LICENSE is kept
  verbatim)
- Character credit (upstream README and manifest): **ZipZipPipe** — the
  “Whale Girl” sticker character; the sprites were generated from their design.

Local changes made by Polaris: the upstream sheet files and manifest are kept
unchanged except that `walk.png` was mirrored horizontally so the existing
right-facing rig convention works for both walking directions. Polaris's
`src/DafeiyuVllnRig.tsx` is its own small Canvas 2D player that reads the
state metadata (frames / fps / playback / pingpong) from `manifest.json`.
These files are used for the non-commercial open-source Polaris project with
the upstream author and character credit preserved.
