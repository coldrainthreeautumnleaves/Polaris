import { useEffect, useRef } from "react";
import walkStrip from "./assets/dafeiyu-gpt/walk.png";
import idleStrip from "./assets/dafeiyu-gpt/idle.png";
import waveStrip from "./assets/dafeiyu-gpt/wave.png";
import cheerStrip from "./assets/dafeiyu-gpt/cheer.png";
import stretchStrip from "./assets/dafeiyu-gpt/stretch.png";
import danceStrip from "./assets/dafeiyu-gpt/dance.png";
import lookStrip from "./assets/dafeiyu-gpt/look.png";
import sitStrip from "./assets/dafeiyu-gpt/sit.png";
import dragStrip from "./assets/dafeiyu-gpt/drag.png";
import talkStrip from "./assets/dafeiyu-gpt/talk.png";

export type GptRigMode = "idle" | "walk" | "look" | "wave" | "cheer" | "stretch" | "dance" | "crouch" | "talk" | "poked" | "dragging";
type RigFacing = "front" | "left" | "right";
type GptClipId = "walk" | "idle" | "wave" | "cheer" | "stretch" | "dance" | "look" | "sit" | "drag" | "talk";

type GptClip = { src: string; fps: number; loop: boolean };
const CLIPS: Record<GptClipId, GptClip> = {
    // 8-frame generated sheets: these fps values keep each action gentle and
    // readable at desktop-pet size instead of rushing through the loop.
    walk: { src: walkStrip, fps: 6, loop: true },
    idle: { src: idleStrip, fps: 2.5, loop: true },
    wave: { src: waveStrip, fps: 4, loop: true },
    cheer: { src: cheerStrip, fps: 5, loop: true },
    stretch: { src: stretchStrip, fps: 3.5, loop: true },
    dance: { src: danceStrip, fps: 4, loop: true },
    look: { src: lookStrip, fps: 4, loop: true },
    sit: { src: sitStrip, fps: 3, loop: false },
    drag: { src: dragStrip, fps: 4, loop: true },
    talk: { src: talkStrip, fps: 5, loop: true },
};

const FRAME_W = 384;
const FRAME_H = 512;
const FRAME_COUNT = 8;
const CANVAS_W = FRAME_W;
const CANVAS_H = FRAME_H;
const cache = new Map<GptClipId, HTMLImageElement>();
const MAX_CACHE = 4;

function loadStrip(id: GptClipId): Promise<HTMLImageElement> {
    const existing = cache.get(id);
    if (existing) {
        cache.delete(id);
        cache.set(id, existing);
        return Promise.resolve(existing);
    }
    return new Promise((resolve, reject) => {
        const image = new Image();
        image.onload = () => {
            cache.set(id, image);
            while (cache.size > MAX_CACHE) {
                const oldest = cache.keys().next().value;
                if (oldest === undefined)
                    break;
                cache.delete(oldest);
            }
            resolve(image);
        };
        image.onerror = () => reject(new Error(`无法加载大肥鱼动作图集：${id}`));
        image.src = CLIPS[id].src;
    });
}

function clipFor(mode: GptRigMode): GptClipId {
    if (mode === "walk")
        return "walk";
    if (mode === "look")
        return "look";
    if (mode === "wave" || mode === "poked")
        return "wave";
    if (mode === "cheer")
        return "cheer";
    if (mode === "stretch")
        return "stretch";
    if (mode === "dance")
        return "dance";
    if (mode === "crouch")
        return "sit";
    if (mode === "dragging")
        return "drag";
    if (mode === "talk")
        return "talk";
    return "idle";
}

/**
 * Polaris 大肥鱼动作播放器（0.2.9 WIP）。
 *
 * 动作素材是本项目用 AI 生图模型按大肥鱼参考图生成的 9 张 8 帧序列图
 * （走路、待机、挥手、欢呼、伸懒腰、跳舞、张望、坐下、拎起），存放在
 * src/assets/dafeiyu-gpt/。本文件是自研 Canvas 2D 播放器：按 384×512 的
 * 单元格切帧、按各自的 fps 循环/单次播放，并按实际移动方向镜像走路。
 * 角色形象出处与非商业署名见 src/assets/dafeiyu-gpt/NOTICE.md。
 */
export function DafeiyuGptRig({ mode, facing }: { mode: GptRigMode; facing: RigFacing }) {
    const canvasRef = useRef<HTMLCanvasElement | null>(null);
    const clipId = clipFor(mode);
    const mirror = facing === "left" && mode === "walk";
    useEffect(() => {
        const canvas = canvasRef.current;
        if (!canvas)
            return;
        const ctx = canvas.getContext("2d");
        if (!ctx)
            return;
        let disposed = false;
        let raf = 0;
        let start = 0;
        let image: HTMLImageElement | null = null;
        const clip = CLIPS[clipId];
        ctx.imageSmoothingEnabled = true;
        ctx.imageSmoothingQuality = "high";

        const load = async () => {
            try {
                const loaded = await loadStrip(clipId);
                if (disposed)
                    return;
                image = loaded;
                start = performance.now();
            }
            catch {
                // Keep the previous frame on canvas if a strip fails to load.
            }
        };
        void load();

        const draw = (now: number) => {
            if (disposed)
                return;
            if (image) {
                const elapsed = Math.max(0, (now - start) / 1000);
                let frame = Math.floor(elapsed * clip.fps);
                if (clip.loop)
                    frame %= FRAME_COUNT;
                else
                    frame = Math.min(frame, FRAME_COUNT - 1);
                ctx.clearRect(0, 0, CANVAS_W, CANVAS_H);
                ctx.save();
                ctx.translate(CANVAS_W / 2, 0);
                ctx.scale(mirror ? -1 : 1, 1);
                ctx.drawImage(image, frame * FRAME_W, 0, FRAME_W, FRAME_H, -CANVAS_W / 2, 0, CANVAS_W, CANVAS_H);
                ctx.restore();
            }
            raf = requestAnimationFrame(draw);
        };
        raf = requestAnimationFrame(draw);
        return () => {
            disposed = true;
            cancelAnimationFrame(raf);
        };
    }, [clipId, facing, mode]);

    return (
        <div className="pet-art pet-art-dafeiyu pet-rig-outer" aria-hidden="true">
            <div className="pet-rig pet-gpt-rig" data-rig={mode} data-rig-engine="gpt" data-clip-id={clipId} data-mirrored={mirror ? "true" : "false"}>
                <canvas ref={canvasRef} className="pet-rig-canvas" width={CANVAS_W} height={CANVAS_H} />
            </div>
        </div>
    );
}
