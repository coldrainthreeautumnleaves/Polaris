import { useEffect, useRef } from "react";
import idleSheet from "./assets/dafeiyu-vlln/idle.png";
import workingSheet from "./assets/dafeiyu-vlln/working.png";
import celebrateSheet from "./assets/dafeiyu-vlln/celebrate.png";
import errorSheet from "./assets/dafeiyu-vlln/error.png";
import disappointedSheet from "./assets/dafeiyu-vlln/disappointed.png";
import joySheet from "./assets/dafeiyu-vlln/joy.png";
import eatSheet from "./assets/dafeiyu-vlln/eat.png";
import playSheet from "./assets/dafeiyu-vlln/play.png";
import dragSheet from "./assets/dafeiyu-vlln/drag.png";
import walkSheet from "./assets/dafeiyu-vlln/walk.png";
import sleepSheet from "./assets/dafeiyu-vlln/sleep.png";
import wakeSheet from "./assets/dafeiyu-vlln/wake.png";
import welcomeSheet from "./assets/dafeiyu-vlln/welcome.png";
import thinkSheet from "./assets/dafeiyu-vlln/think.png";
import waitSheet from "./assets/dafeiyu-vlln/wait.png";

export type VllnRigMode = "idle" | "walk" | "look" | "wave" | "cheer" | "stretch" | "dance" | "crouch" | "talk" | "poked" | "dragging" | "error";
type VllnState = "idle" | "working" | "celebrate" | "error" | "disappointed" | "joy" | "eat" | "play" | "drag" | "walk" | "sleep" | "wake" | "welcome" | "think" | "wait";
type Playback = "loop" | "once" | "pingpong";
type Clip = { src: string; frames: number; fps: number; playback: Playback };

// 数值来自 vlln/whale-girl 的 lib/assets/manifest.json（whale-girl 角色）。
const CLIPS: Record<VllnState, Clip> = {
    idle: { src: idleSheet, frames: 3, fps: 2, playback: "loop" },
    working: { src: workingSheet, frames: 3, fps: 3, playback: "loop" },
    celebrate: { src: celebrateSheet, frames: 3, fps: 4, playback: "loop" },
    error: { src: errorSheet, frames: 2, fps: 8, playback: "once" },
    disappointed: { src: disappointedSheet, frames: 2, fps: 2, playback: "loop" },
    joy: { src: joySheet, frames: 2, fps: 5, playback: "loop" },
    eat: { src: eatSheet, frames: 3, fps: 8, playback: "loop" },
    play: { src: playSheet, frames: 3, fps: 4, playback: "loop" },
    drag: { src: dragSheet, frames: 1, fps: 5, playback: "loop" },
    walk: { src: walkSheet, frames: 3, fps: 6, playback: "pingpong" },
    sleep: { src: sleepSheet, frames: 2, fps: 1, playback: "loop" },
    wake: { src: wakeSheet, frames: 2, fps: 3, playback: "once" },
    welcome: { src: welcomeSheet, frames: 2, fps: 3, playback: "loop" },
    think: { src: thinkSheet, frames: 1, fps: 2, playback: "loop" },
    wait: { src: waitSheet, frames: 1, fps: 2, playback: "loop" },
};

const MODE_STATE: Record<VllnRigMode, VllnState> = {
    idle: "idle",
    walk: "walk",
    look: "think",
    wave: "welcome",
    cheer: "celebrate",
    stretch: "joy",
    dance: "play",
    crouch: "sleep",
    talk: "working",
    poked: "joy",
    dragging: "drag",
    error: "error",
};

const FRAME_SIZE = 256;
type VllnAssets = Record<VllnState, HTMLImageElement>;
let assetsPromise: Promise<VllnAssets> | null = null;

function loadImage(src: string): Promise<HTMLImageElement> {
    return new Promise((resolve, reject) => {
        const image = new Image();
        image.onload = () => resolve(image);
        image.onerror = () => reject(new Error("无法加载 vlln/whale-girl 动作素材"));
        image.src = src;
    });
}

function loadAssets(): Promise<VllnAssets> {
    if (!assetsPromise) {
        const entries = Object.entries(CLIPS) as [VllnState, Clip][];
        assetsPromise = Promise.all(entries.map(async ([state, clip]) => [state, await loadImage(clip.src)] as const))
            .then((pairs) => Object.fromEntries(pairs) as VllnAssets);
    }
    return assetsPromise;
}

function frameFor(clip: Clip, elapsed: number): number {
    const count = clip.frames;
    if (count <= 1)
        return 0;
    const tick = Math.floor(elapsed * clip.fps);
    if (clip.playback === "once")
        return Math.min(tick, count - 1);
    if (clip.playback === "pingpong") {
        const span = 2 * (count - 1);
        const pos = tick % span;
        return pos < count ? pos : span - pos;
    }
    return tick % count;
}

/**
 * Polaris 大肥鱼动作播放器（0.2.9 WIP）。
 *
 * 动作素材直接使用开源 DSH 插件 vlln/whale-girl（MIT，作者 Sam Gao）的
 * 鲸鱼娘 15 张状态图；角色形象来自 ZipZipPipe 的鲸鱼娘表情包，仓库与
 * 角色来处见 src/assets/dafeiyu-vlln/NOTICE.md 与 LICENSE。
 *
 * 本文件只负责按 manifest 的 frames / fps / playback（loop、once、
 * pingpong）切帧播放：idle 待机、walk 3 帧 pingpong 正常双腿走路、
 * working 说话/工作、welcome 倾听、think 思考、celebrate 欢呼、error 失败、
 * drag 被拎起等。walk.png 已逐帧水平翻转成朝右，左走时再整体镜像。
 */
export function DafeiyuVllnRig({ mode, facing }: { mode: VllnRigMode; facing: "front" | "left" | "right" }) {
    const canvasRef = useRef<HTMLCanvasElement | null>(null);
    const state = MODE_STATE[mode];
    const mirror = state === "walk" && facing === "left";
    const mirrorRef = useRef(mirror);
    mirrorRef.current = mirror;

    useEffect(() => {
        const canvas = canvasRef.current;
        if (!canvas)
            return;
        const ctx = canvas.getContext("2d");
        if (!ctx)
            return;
        let disposed = false;
        let raf = 0;
        let assets: VllnAssets | null = null;
        let startedAt = 0;
        ctx.imageSmoothingEnabled = true;
        ctx.imageSmoothingQuality = "high";
        void loadAssets().then((loaded) => {
            if (disposed)
                return;
            assets = loaded;
            startedAt = performance.now();
        }).catch(() => { });
        const draw = (now: number) => {
            if (disposed)
                return;
            if (assets) {
                const clip = CLIPS[state];
                const image = assets[state];
                const frame = frameFor(clip, Math.max(0, (now - startedAt) / 1000));
                ctx.clearRect(0, 0, FRAME_SIZE, FRAME_SIZE);
                ctx.save();
                if (mirrorRef.current) {
                    ctx.translate(FRAME_SIZE, 0);
                    ctx.scale(-1, 1);
                }
                ctx.drawImage(image, frame * FRAME_SIZE, 0, FRAME_SIZE, FRAME_SIZE, 0, 0, FRAME_SIZE, FRAME_SIZE);
                ctx.restore();
            }
            raf = requestAnimationFrame(draw);
        };
        raf = requestAnimationFrame(draw);
        return () => {
            disposed = true;
            cancelAnimationFrame(raf);
        };
    }, [state]);

    return (
        <div className="pet-art pet-art-dafeiyu pet-rig-outer" aria-hidden="true">
            <div className="pet-rig pet-vlln-rig" data-rig={mode} data-rig-engine="vlln" data-clip-id={state} data-mirrored={mirror ? "true" : "false"}>
                <canvas ref={canvasRef} className="pet-rig-canvas" width={FRAME_SIZE} height={FRAME_SIZE} />
            </div>
        </div>
    );
}
