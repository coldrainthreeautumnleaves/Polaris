import { useEffect, useRef } from "react";
import headImg from "./assets/dafeiyu-parts/head.png";
import bodyImg from "./assets/dafeiyu-parts/body.png";
import armNearImg from "./assets/dafeiyu-parts/arm-near.png";
import armFarImg from "./assets/dafeiyu-parts/arm-far.png";
import legNearImg from "./assets/dafeiyu-parts/leg-near.png";
import legFarImg from "./assets/dafeiyu-parts/leg-far.png";
import tailImg from "./assets/dafeiyu-parts/tail.png";

export type CustomRigMode = "idle" | "walk" | "look" | "wave" | "cheer" | "stretch" | "dance" | "crouch" | "talk" | "poked" | "dragging" | "error";
type Facing = "front" | "left" | "right";

const W = 480;
const H = 600;
const DEG = Math.PI / 180;
type Part = { img: HTMLImageElement; x: number; y: number; w: number; h: number; pivot: [number, number] };
type Assets = { tail: Part; armFar: Part; legFar: Part; legNear: Part; body: Part; armNear: Part; head: Part };

type Pose = {
    headRot: number; headY: number;
    bodyRot: number; bodyY: number;
    armN: number; armF: number;
    legN: number; legF: number; liftN: number; liftF: number;
    tail: number;
    rootY: number; rootSY: number; rootRot: number;
};

const ZERO: Pose = { headRot: 0, headY: 0, bodyRot: 0, bodyY: 0, armN: 0, armF: 0, legN: 0, legF: 0, liftN: 0, liftF: 0, tail: 0, rootY: 0, rootSY: 1, rootRot: 0 };
let assetsPromise: Promise<Assets> | null = null;

function loadImage(src: string): Promise<HTMLImageElement> {
    return new Promise((resolve, reject) => {
        const image = new Image();
        image.onload = () => resolve(image);
        image.onerror = () => reject(new Error("无法加载自研大肥鱼零件"));
        image.src = src;
    });
}

function loadAssets(): Promise<Assets> {
    if (!assetsPromise) {
        assetsPromise = Promise.all([
            loadImage(tailImg), loadImage(armFarImg), loadImage(legFarImg), loadImage(legNearImg),
            loadImage(bodyImg), loadImage(armNearImg), loadImage(headImg),
        ]).then(([tail, armFar, legFar, legNear, body, armNear, head]) => ({
            tail: { img: tail, x: 65, y: 255, w: 147, h: 134, pivot: [186, 322] },
            armFar: { img: armFar, x: 320, y: 282, w: 59, h: 109, pivot: [326, 298] },
            legFar: { img: legFar, x: 248, y: 389, w: 89, h: 186, pivot: [292, 400] },
            legNear: { img: legNear, x: 160, y: 388, w: 96, h: 187, pivot: [208, 400] },
            body: { img: body, x: 129, y: 245, w: 232, h: 210, pivot: [245, 360] },
            armNear: { img: armNear, x: 106, y: 282, w: 56, h: 109, pivot: [156, 298] },
            head: { img: head, x: 111, y: 20, w: 269, h: 260, pivot: [245, 245] },
        }));
    }
    return assetsPromise;
}

function targetPose(mode: CustomRigMode, t: number): Pose {
    const p: Pose = { ...ZERO };
    const walkPhase = t * Math.PI * 2 * 1.45;
    switch (mode) {
        case "walk": {
            const s = Math.sin(walkPhase);
            p.legN = -13 * s;
            p.legF = 13 * s;
            p.liftN = -5 * Math.max(0, s);
            p.liftF = -5 * Math.max(0, -s);
            p.armN = 8 * s;
            p.armF = 8 * s;
            p.bodyY = -2.2 * Math.abs(s);
            p.rootY = -2.2 * Math.abs(s);
            p.bodyRot = 1.3 * s;
            p.headRot = 1.2 * Math.sin(walkPhase + 0.4);
            p.headY = -1.2 * Math.abs(s);
            p.tail = 6 * Math.sin(walkPhase + 0.5);
            p.rootRot = 0.8 * s;
            break;
        }
        case "wave":
            p.headRot = -5 + 1.5 * Math.sin(t * 6);
            p.headY = -1;
            p.armN = -72 + 10 * Math.sin(t * 12);
            p.armF = 3 * Math.sin(t * 1.2 + 0.5);
            p.bodyY = -0.8 * Math.abs(Math.sin(t * 6));
            p.tail = 6 * Math.sin(t * 2.5);
            break;
        case "look":
            p.headRot = -4 + 1.2 * Math.sin(t * 1.2);
            p.headY = -1.5;
            p.bodyRot = -1.5 + 0.6 * Math.sin(t * 0.9);
            p.armN = 4;
            p.armF = -4;
            p.tail = 5 * Math.sin(t * 1.1);
            break;
        case "talk":
            p.headRot = 1.2 * Math.sin(t * 1.8);
            p.headY = 1.8 * Math.sin(t * 8.5);
            p.bodyY = -0.6 * Math.abs(Math.sin(t * 4.5));
            p.armN = 6 + 7 * Math.sin(t * 3.5);
            p.armF = -4 - 6 * Math.sin(t * 3.1 + 1);
            p.tail = 5 * Math.sin(t * 2.2);
            break;
        case "cheer": {
            const b = Math.abs(Math.sin(t * 8.5));
            p.rootY = -10 * b;
            p.rootSY = 1 - 0.02 * (1 - b);
            p.armN = -55 - 10 * Math.sin(t * 8.5);
            p.armF = 55 + 10 * Math.sin(t * 8.5);
            p.headRot = 2 * Math.sin(t * 8.5);
            p.headY = -2 * b;
            p.bodyRot = 2 * Math.sin(t * 8.5);
            p.tail = 10 * Math.sin(t * 8.5);
            break;
        }
        case "error":
            p.headRot = 3;
            p.headY = 5;
            p.bodyRot = -1.5;
            p.bodyY = 2;
            p.armN = 5;
            p.armF = -5;
            p.tail = -8;
            p.rootSY = 0.985;
            break;
        case "crouch":
            p.rootY = 18;
            p.rootSY = 0.93;
            p.headY = 6;
            p.armN = 5;
            p.armF = -5;
            break;
        case "stretch":
            p.armN = -70;
            p.armF = 70;
            p.rootY = -3 * Math.abs(Math.sin(t * 3));
            p.rootSY = 1.02;
            p.headY = -2;
            p.tail = 5 * Math.sin(t * 2);
            break;
        case "dance": {
            const ph = t * Math.PI * 2 * 2;
            p.bodyRot = 6 * Math.sin(ph);
            p.rootY = -2 * Math.abs(Math.sin(ph));
            p.armN = 10 * Math.sin(ph);
            p.armF = -10 * Math.sin(ph);
            p.headRot = 3 * Math.sin(ph + 0.6);
            p.tail = 8 * Math.sin(ph * 2);
            p.legN = -4 * Math.sin(ph);
            p.legF = 4 * Math.sin(ph);
            break;
        }
        case "poked": {
            const hop = Math.abs(Math.sin(t * 14));
            p.rootY = -5 * hop;
            p.rootSY = 0.98;
            p.armN = -10;
            p.armF = 10;
            p.headY = -1;
            break;
        }
        case "dragging":
            p.rootRot = 4 * Math.sin(t * 4);
            p.rootY = -2;
            p.legN = -4;
            p.legF = 4;
            p.armN = 10;
            p.armF = -10;
            p.tail = 8 * Math.sin(t * 3);
            p.headRot = 2 * Math.sin(t * 2);
            break;
        default: // idle
            p.headRot = 1.2 * Math.sin(t * 0.8);
            p.headY = -0.8 + 0.8 * Math.sin(t * 1.4);
            p.bodyY = -0.7 + 0.7 * Math.sin(t * 1.4);
            p.armN = 2 * Math.sin(t * 1.2 + 0.3);
            p.armF = -2 * Math.sin(t * 1.2 + 0.3);
            p.tail = 4 * Math.sin(t);
            break;
    }
    return p;
}

/**
 * Polaris 自研大肥鱼分层角色（0.2.9 WIP）。
 *
 * 美术：按用户建议，用 GPT 以参考图生成的新母图 / 8 件拆件表，再由项目
 * 自己切成独立零件（src/assets/dafeiyu-parts/）。不是 Coopanion 的贴图。
 * 运动：自研 Canvas 2D 分层动画 — 整腿绕髋交替摆动并抬起，双臂反向摆，
 * 身体/头部/尾巴用平滑收敛的摆动，头、身体、手臂、腿、尾巴各自绕 pivot。
 * 角色二创权利说明见 artwork/dafeiyu-rig/NOTICE.md 与 THIRD_PARTY_NOTICES.md。
 */
export function DafeiyuCustomRig({ mode, facing }: { mode: CustomRigMode; facing: Facing }) {
    const canvasRef = useRef<HTMLCanvasElement | null>(null);
    const modeRef = useRef(mode);
    const facingRef = useRef(facing);
    modeRef.current = mode;
    facingRef.current = facing;

    useEffect(() => {
        const canvas = canvasRef.current;
        if (!canvas)
            return;
        const ctx = canvas.getContext("2d");
        if (!ctx)
            return;
        let disposed = false;
        let raf = 0;
        let assets: Assets | null = null;
        let startedAt = 0;
        let last = performance.now();
        const cur: Pose = { ...ZERO };
        ctx.imageSmoothingEnabled = true;
        ctx.imageSmoothingQuality = "high";
        void loadAssets().then((loaded) => {
            if (disposed)
                return;
            assets = loaded;
            startedAt = performance.now();
            last = startedAt;
        }).catch(() => { });

        const drawPart = (part: Part, rot: number, ty: number) => {
            const [px, py] = part.pivot;
            ctx.save();
            ctx.translate(px, py + ty);
            ctx.rotate(rot * DEG);
            ctx.translate(-px, -py);
            ctx.drawImage(part.img, part.x, part.y, part.w, part.h);
            ctx.restore();
        };

        const draw = (now: number) => {
            if (disposed)
                return;
            const dt = Math.min(0.05, Math.max(0, (now - last) / 1000));
            last = now;
            ctx.clearRect(0, 0, W, H);
            if (assets) {
                const t = Math.max(0, (now - startedAt) / 1000);
                const target = targetPose(modeRef.current, t);
                const k = 1 - Math.exp(-16 * dt);
                for (const key of Object.keys(ZERO) as (keyof Pose)[])
                    cur[key] += (target[key] - cur[key]) * k;

                ctx.save();
                if (facingRef.current === "left") {
                    ctx.translate(W, 0);
                    ctx.scale(-1, 1);
                }
                // 地面柔影
                ctx.fillStyle = "rgba(28, 38, 64, 0.13)";
                ctx.beginPath();
                ctx.ellipse(240, 585, 101, 11, 0, 0, Math.PI * 2);
                ctx.fill();
                // 根节点：以脚底为轴做起伏、压缩和倾斜
                ctx.translate(240, 592);
                ctx.rotate(cur.rootRot * DEG);
                ctx.scale(1, cur.rootSY);
                ctx.translate(-240, -592 + cur.rootY);
                // 尾巴 → 远臂 → 双腿 → 身体 → 近臂 → 头
                drawPart(assets.tail, cur.tail, 0);
                drawPart(assets.armFar, cur.armF, 0);
                drawPart(assets.legFar, cur.legF, cur.liftF);
                drawPart(assets.legNear, cur.legN, cur.liftN);
                ctx.save();
                ctx.translate(245, 360);
                ctx.rotate(cur.bodyRot * DEG);
                ctx.translate(-245, -360);
                ctx.drawImage(assets.body.img, assets.body.x, assets.body.y + cur.bodyY, assets.body.w, assets.body.h);
                ctx.restore();
                drawPart(assets.armNear, cur.armN, 0);
                drawPart(assets.head, cur.headRot, cur.headY);
                ctx.restore();
            }
            raf = requestAnimationFrame(draw);
        };
        raf = requestAnimationFrame(draw);
        return () => {
            disposed = true;
            cancelAnimationFrame(raf);
        };
    }, []);

    return (
        <div className="pet-art pet-art-dafeiyu pet-rig-outer" aria-hidden="true">
            <div className="pet-rig pet-custom-rig" data-rig={mode} data-rig-engine="custom" data-clip-id={mode} data-mirrored={facing === "left" ? "true" : "false"}>
                <canvas ref={canvasRef} className="pet-rig-canvas" width={W} height={H} />
            </div>
        </div>
    );
}
