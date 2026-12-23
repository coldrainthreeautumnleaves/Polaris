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

## Character / fan-work rights

The 大肥鱼 / 鲸鱼娘 character is a community fan character: original concept
溟月 by **上善无形**, DeepSeek maid version by **ZipZipPipe**. Upstream
projects document the character's fan-use terms as **CC BY-NC-SA 4.0**
(attribution, non-commercial, share-alike). Polaris uses this appearance only
for non-commercial, non-endorsed fan use and does not claim ownership of the
character design, and does not register or claim copyright, trademark, or
other exclusive rights in the character, its name, or the artwork. All rights
in the character design remain with its creators; if a rights holder asks,
these assets should be removed or replaced.
