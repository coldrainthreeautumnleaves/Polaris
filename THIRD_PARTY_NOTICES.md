# Third-party notices / 第三方内容来处

Polaris's own source code is MIT-licensed (see `LICENSE`). The following
third-party work is included with the repository and remains under its own
license and credits.

## 大肥鱼（鲸鱼娘）桌宠状态图 — vlln/whale-girl

- Source: <https://github.com/vlln/whale-girl>
- Author / copyright: Sam Gao (vlln), 2026
- License: MIT — the upstream license text is kept verbatim at
  `src/assets/dafeiyu-vlln/LICENSE`
- Character credit (upstream README and manifest): **ZipZipPipe**, the
  “Whale Girl” sticker character; the upstream sprites were generated from
  that design.
- Files included: `src/assets/dafeiyu-vlln/` — the 15 whale-girl state sheets
  (`idle`, `working`, `celebrate`, `error`, `disappointed`, `joy`, `eat`,
  `play`, `drag`, `walk`, `sleep`, `wake`, `welcome`, `think`, `wait`), the
  upstream `manifest.json`, and the upstream `LICENSE`.
- Local changes: `walk.png` is mirrored horizontally so the existing rig
  faces right and mirrors for leftward walking; `src/DafeiyuVllnRig.tsx` is
  Polaris's own Canvas 2D player for the manifest's frames / fps / playback
  modes. Full provenance is also in `src/assets/dafeiyu-vlln/NOTICE.md`.
- Use: non-commercial open-source hobby use with the upstream author and
  character credit preserved. Not affiliated with or endorsed by vlln,
  ZipZipPipe, DeepSeek, or any other rights holder.

### 二创角色权利 / fan-character rights

大肥鱼 / 鲸鱼娘 is a community fan character, not an official DeepSeek
character. Original concept **溟月** by **上善无形**; DeepSeek maid version by
**ZipZipPipe**. Upstream projects document the character's fan-use terms as
**CC BY-NC-SA 4.0** (attribution, non-commercial, share-alike):
<https://creativecommons.org/licenses/by-nc-sa/4.0/deed.zh-hans>. Polaris
uses the appearance for non-commercial, non-endorsed fan use only, keeps the
creator credit, and does not claim ownership or register rights in the
character. Polaris does not register or claim copyright, trademark, or other
exclusive rights in the 大肥鱼 / 鲸鱼娘 character, its name, or these
state-art images; those rights remain with their respective creators. If a
rights holder objects or asks for removal, remove/replace the assets promptly.

## Studied/reference projects — not bundled

The following projects were consulted while researching Polaris's desktop pet.
Their code and assets are **not** included in Polaris:

- `Pal-AI-Lab/Coopanion` — pet code AGPL-3.0; its 大肥鱼 textures are separate
  third-party ChatGPT-generated artwork and are not AGPL.
- `PC2005-cloud/dsh-pet` — code MIT; community 大肥鱼 assets CC BY-NC-SA 4.0.
- `zhouCode/dafeiyu-animation-kit` — code MIT; artwork rights indicated as
  unresolved by the upstream.

If any of these are adopted later, their license/credit requirements must be
added here before distribution.
