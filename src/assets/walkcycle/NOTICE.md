# Normal walk-cycle sprites

- Source: <https://github.com/bauerelizabeth07139/dsh-pet-dafeiyu>
- File used: `assets/sprites/dafeiyu-walkpass.png` (renamed `walkpass.png`).
- License: MIT (copyright 2026 bauerelizabeth07139; see `LICENSE.txt`)
- The source manifest records the upstream walk frames as drawn facing right.

This single image is used as the texture atlas for Polaris's self-made WebGL
mesh rig (`src/DafeiyuMeshRig.tsx`): one continuous 50×62 grid skinned to
root/head/arms/legs/feet/tail bones. It is not a frame flipbook and is not used
by the default self-drawn 小极星 character.

Note: the upstream repository declares MIT for its sprites, while the 大肥鱼
character design itself is documented by the dsh-pet upstream as
CC BY-NC-SA 4.0 (see `../dshpet/NOTICE.md` and
`../dshpet/LICENSE-CC-BY-NC-SA-4.0.txt`). Any redistribution should keep the
attribution and non-commercial/share-alike terms of the character design.
