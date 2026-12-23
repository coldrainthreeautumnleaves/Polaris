# Third-party notices / 第三方内容来处

Polaris's own source code is MIT-licensed (see `LICENSE`).

## 大肥鱼分层角色美术（本项目用 GPT 按参考图生成并拆件）

The current 大肥鱼 runtime artwork is Polaris's own newly generated fan artwork,
not copied from any third-party desktop-pet asset pack:

- Source artwork: `artwork/dafeiyu-rig/master.png` (1024×1536 standing master)
  and `artwork/dafeiyu-rig/parts.png` (1536×1024, eight-part sheet). Both were
  generated on 2026-12-23 with the AI image-generation tool, using a previous
  Polaris-generated 大肥鱼 idle frame as the reference image.
- Runtime parts: `src/assets/dafeiyu-parts/*.png` — head, body, near/far arm,
  near/far leg, tail, plus extra fin/ahoge parts — cut out from the generated
  sheet by the project. `artwork/dafeiyu-rig/NOTICE.md` records the generation
  and cutting details.
- Renderer: `src/DafeiyuCustomRig.tsx` is Polaris's own Canvas 2D layered rig
  (head / body / arms / legs / tail pivots, alternating leg gait, arm swing,
  tail sway, and mode poses). No third-party animation player or atlas is
  bundled.

### 二创角色权利 / fan-character rights

大肥鱼 / 鲸鱼娘 is a community fan character, not an official DeepSeek
character. Original concept **溟月** by **上善无形**; DeepSeek maid version by
**ZipZipPipe**. Upstream projects document the character's fan-use terms as
**CC BY-NC-SA 4.0** (attribution, non-commercial, share-alike):
<https://creativecommons.org/licenses/by-nc-sa/4.0/deed.zh-hans>.

Polaris uses this appearance for non-commercial, non-endorsed fan use only,
keeps the creator credits, and does not register or claim copyright, trademark,
or other exclusive rights in the character, its name, or the artwork. Those
rights remain with their respective creators. AI generation does not
independently grant rights to the underlying character design. If a rights
holder objects or asks for removal, remove or replace the assets promptly.

## Studied or evaluated — not bundled in the current tree

- **Pal-AI-Lab/Coopanion** (`cortico-world-desktop-pet`): pet code is
  AGPL-3.0-or-later; its 大肥鱼 whale textures were separately generated with
  ChatGPT and are not covered by AGPL. Its code and textures were evaluated
  briefly and then removed from Polaris; none are bundled now. Official
  license / artwork notices:
  <https://coo.palailab.org/assets/AGPL-3.0.txt>,
  <https://coo.palailab.org/assets/whale-notices.txt>.
- **vlln/whale-girl** (MIT, character credit ZipZipPipe): evaluated and
  replaced; removed.
- **PC2005-cloud/dsh-pet** (code MIT; community artwork CC BY-NC-SA 4.0):
  evaluated as a reference; not bundled.
- **zhouCode/dafeiyu-animation-kit** (code MIT; artwork rights stated as
  unresolved upstream): evaluated; not bundled.

If any of these are adopted later, their licenses and credits must be added
here first.
