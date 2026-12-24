# Third-party notices / 第三方内容来处

Polaris's own source code is MIT-licensed (see `LICENSE`). The bundled
third-party desktop-pet animation assets and code remain under their own
license and credits, listed below.

## 大肥鱼成熟透明动画 — PC2005-cloud/dsh-pet（MIT）

- Upstream project: <https://github.com/PC2005-cloud/dsh-pet>
- Upstream author / copyright: **PC2005-cloud**, 2026
- Upstream code license: **MIT** (© 2026 PC2005-cloud). The full upstream
  `LICENSE` and `README.md` are kept verbatim at `public/dsh-pet/LICENSE` and
  `public/dsh-pet/README.md`.
- Bundled assets: **11 unmodified WebM transparent animations** copied from
  `dsh-pet/assets/webm/` into `public/dsh-pet/webm/`:
  `待机呼吸休闲`, `开心小跑`, `点击回应-元气挥手`, `工作状态-思考冒泡`,
  `碎碎念-对屏碎碎念`, `工作状态-雀跃庆祝`, `工作状态-垂头叹气冒汗`,
  `被鼠标拖拽悬空反馈`, `点击回应-开心跃动`, `优雅女仆舞`, `睡觉-循环`.
  They are VP9-Alpha WebM, 640×360, 24 fps, about 10 s each.
- Polaris integration: `src/DafeiyuDshPetRig.tsx` is Polaris's own small
  `<video>` player adapter (choose the mature clip by conversation/action
  mode, loop, mirror when facing left). The upstream Electron/DSH plugin code
  is not copied; only its animation assets are used.
- Upstream asset terms (README §许可): animations/prompts/source videos are
  allowed for open-source use, subject to the character prototype's image
  license; derivative/redressed works based on this project must include the
  original GitHub URL <https://github.com/PC2005-cloud/dsh-pet> on public
  channels. The upstream README is included for the full text.

### 二创角色权利 / fan-character rights

大肥鱼 / 鲸鱼娘 is a community fan character, **not an official DeepSeek
character**. Original concept **溟月** by **上善无形**
(<https://space.bilibili.com/4456176>); DeepSeek maid version by **ZipZipPipe**
(<https://space.bilibili.com/4168597>). The upstream README states the
character image license is **CC BY-NC-SA 4.0** (attribution, non-commercial,
share-alike): <https://creativecommons.org/licenses/by-nc-sa/4.0/deed.zh-hans>.

Polaris uses these animations for non-commercial, non-endorsed open-source
fan use only, preserves the credits above and the upstream GitHub link, and
does not register or claim copyright, trademark, or other exclusive rights in
the character, its name, or the artwork. Those rights remain with their
respective creators. If a rights holder or upstream author objects or asks
for removal, remove or replace the assets promptly.

## Studied or evaluated — not bundled in the runtime

- **Pal-AI-Lab/Coopanion** (`cortico-world-desktop-pet`): pet code is
  AGPL-3.0-or-later; its 大肥鱼 whale textures were separately generated with
  ChatGPT and are not covered by AGPL. It was integrated and evaluated, then
  replaced by the mature PC2005-cloud/dsh-pet animations; none of its code or
  textures are bundled now. Official notices:
  <https://coo.palailab.org/assets/AGPL-3.0.txt>,
  <https://coo.palailab.org/assets/whale-notices.txt>.
- **moeru-ai/airi** (MIT), **ayangweb/BongoCat** (Apache-2.0),
  **Open-LLM-VTuber/Open-LLM-VTuber** (MIT), **LorisYounger/VPet**
  (Apache-2.0): evaluated as alternatives; not bundled.
- **vlln/whale-girl** (MIT): evaluated and removed.
- **zhouCode/dafeiyu-animation-kit**: evaluated; not used.
- `artwork/dafeiyu-rig/` (master + parts sheet) and `src/assets/dafeiyu-parts/`:
  Polaris's own earlier GPT-generated experiment; **not used by the runtime**
  and kept only as source artwork. See its own NOTICE.
