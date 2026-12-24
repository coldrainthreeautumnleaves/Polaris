import { useEffect, useRef } from "react";

export type WhaleRigMode = "idle" | "walk" | "look" | "wave" | "cheer" | "stretch" | "dance" | "crouch" | "talk" | "poked" | "dragging" | "error" | "bump" | "hurt" | "cry" | "dizzy";

type Facing = "front" | "left" | "right";
type BodyController = {
    pet: { x: number; mode: string; facing: number };
    step: (dt: number) => void;
    render: (draw?: boolean) => void;
    resize: () => void;
    stopWalk: (id?: number) => void;
    walkTo: (x: number, run: boolean, id: number) => boolean;
    setListening: (on: boolean) => void;
    setThinking: (on: boolean) => void;
    setExpr: (name: string, seconds?: number) => unknown;
    doWord: (word: string) => unknown;
    talk: () => void;
    dispose?: () => void;
};

const STAGE_W = 1_000_000;
const STAGE_H = 400;
const FLOOR_Y = 386;
const STAGE_S = 1.65;
const VIEW_W = 420;
const VIEW_H = 400;
const START_X = 500_000;
const WALK_LEAD = 100_000;
const WALK_SPEED = 128;

const moduleUrl = (path: string) => new URL(path, window.location.origin).href;
const importModule = (url: string): Promise<any> => import(/* @vite-ignore */ url);

/**
 * Polaris 大肥鱼角色（0.2.9 WIP）：直接使用 Coopanion 的开源鲸鱼娘桌宠 rig。
 *
 * 分件模型、实时脸、弹簧、步态和身体 kit 来自 Pal-AI-Lab/Coopanion 的
 * cortico-world-desktop-pet（AGPL-3.0-or-later；web/whale 贴图的单独
 * 来源见 public/coopanion/THIRD_PARTY_NOTICES.md 与 THIRD_PARTY_NOTICES.md）。
 *
 * 本文件只是 Polaris 的适配层：把 PetApp 的 mode 映射为 kit 的
 * listening / thinking / talk / expressions / motions，并用随窗口移动的
 * 相机 viewBox 让鲸鱼娘在虚拟宽舞台上持续行走（不是原地踏步）。
 */
export function DafeiyuWhaleRig({ mode, facing }: { mode: WhaleRigMode; facing: Facing }) {
    const svgRef = useRef<SVGSVGElement | null>(null);
    const petGRef = useRef<SVGGElement | null>(null);
    const fxGRef = useRef<SVGGElement | null>(null);
    const shadowRef = useRef<SVGEllipseElement | null>(null);
    const modeRef = useRef(mode);
    const facingRef = useRef(facing);
    const ctlRef = useRef<BodyController | null>(null);
    const walkRef = useRef({ id: 0, seq: 0, dir: 0 });
    const appliedModeRef = useRef<WhaleRigMode | null>(null);
    modeRef.current = mode;
    facingRef.current = facing;

    // React mode/facing -> kit state. 只在下发状态变化时调用；walk 的持续驱动在 rAF 中。
    const applyMode = (nextMode: WhaleRigMode) => {
        const ctl = ctlRef.current;
        if (!ctl)
            return;
        // These reactions leave the body seated / dizzy; stand up before anything else.
        if ((appliedModeRef.current === "cry" || appliedModeRef.current === "dizzy") && nextMode !== appliedModeRef.current)
            ctl.doWord("stand");
        ctl.setListening(false);
        ctl.setThinking(false);
        switch (nextMode) {
            case "idle":
                ctl.setExpr("neutral", 0.1);
                break;
            case "walk":
                ctl.setExpr("neutral", 0.1);
                break;
            case "look":
                ctl.setThinking(true);
                break;
            case "wave":
                ctl.doWord("wave");
                ctl.setListening(true);
                break;
            case "talk":
                break;
            case "cheer":
                ctl.doWord("flap");
                ctl.setExpr("happy", 1.6);
                break;
            case "error":
                ctl.setExpr("sad", 3);
                break;
            case "crouch":
                ctl.doWord("sit");
                break;
            case "dance":
                ctl.doWord("dance");
                break;
            case "stretch":
                ctl.doWord("flap");
                ctl.setExpr("excited", 1.4);
                break;
            case "poked":
                ctl.doWord("hop");
                ctl.setExpr("surprised", 0.8);
                break;
            case "dragging":
                ctl.setExpr("dragged", 5);
                break;
            // Custom landing-pain reaction tiers, selected by fall height in PetApp.
            case "bump":
                ctl.setExpr("surprised", 0.85);
                break;
            case "hurt":
                ctl.doWord("shiver");
                ctl.setExpr("sad", 2.2);
                break;
            case "cry":
                ctl.doWord("sit");
                ctl.setExpr("cry", 2.8);
                break;
            case "dizzy":
                ctl.doWord("dizzy");
                break;
        }
        appliedModeRef.current = nextMode;
    };
    const applyModeRef = useRef(applyMode);
    applyModeRef.current = applyMode;

    useEffect(() => {
        const svg = svgRef.current;
        const petG = petGRef.current;
        const fxG = fxGRef.current;
        const shadow = shadowRef.current;
        if (!svg || !petG || !fxG || !shadow)
            return;
        let disposed = false;
        let raf = 0;
        let ctl: BodyController | null = null;
        let figure: any = null;
        let lastTalk = 0;

        void (async () => {
            try {
                const [bodyMod, figureMod] = await Promise.all([
                    importModule(moduleUrl("/coopanion/web/kit/body.js")),
                    importModule(moduleUrl("/coopanion/web/whale/figure.js")),
                ]);
                const whale = await figureMod.createWhaleFigure(undefined, { scheme: "deepseek" });
                if (disposed) {
                    whale.dispose?.();
                    return;
                }
                figure = whale;
                ctl = bodyMod.createPet({ petG, shadowEl: shadow, fxG }, {
                    sfx: { play() { } },
                    figure: whale,
                    roam: "off",
                    enter: "drop",
                    startX: START_X,
                    bounds: () => ({ W: STAGE_W, H: STAGE_H, floorY: FLOOR_Y, S: STAGE_S }),
                    travelSpeed: () => WALK_SPEED,
                }) as BodyController;
                if (disposed) {
                    ctl.dispose?.();
                    whale.dispose?.();
                    return;
                }
                ctlRef.current = ctl;
                ctl.resize();
                applyModeRef.current(modeRef.current);
                let last = performance.now();

                const frame = (now: number) => {
                    if (disposed || !ctl)
                        return;
                    const dt = Math.min(0.05, (now - last) / 1000);
                    last = now;
                    const currentMode = modeRef.current;
                    if (currentMode === "walk") {
                        const dir = facingRef.current === "left" ? -1 : 1;
                        // 若还没开始走、方向变了，或 kit 自己回到了 idle，则继续朝当前方向走。
                        if (walkRef.current.dir !== dir || ctl.pet.mode === "idle") {
                            if (walkRef.current.dir && walkRef.current.id)
                                ctl.stopWalk(walkRef.current.id);
                            const id = ++walkRef.current.seq;
                            walkRef.current.dir = dir;
                            walkRef.current.id = id;
                            ctl.setListening(false);
                            ctl.setThinking(false);
                            ctl.walkTo(ctl.pet.x + dir * WALK_LEAD, false, id);
                        }
                    }
                    else if (walkRef.current.dir) {
                        ctl.stopWalk(walkRef.current.id);
                        walkRef.current.dir = 0;
                    }
                    if (currentMode === "talk" && now - lastTalk > 80) {
                        ctl.talk();
                        lastTalk = now;
                    }
                    ctl.step(dt);
                    ctl.render();
                    // 相机跟随身体：虚拟舞台很宽，窗口里始终显示身体附近这一块。
                    svg.setAttribute("viewBox", `${ctl.pet.x - VIEW_W / 2} 0 ${VIEW_W} ${VIEW_H}`);
                    raf = requestAnimationFrame(frame);
                };
                raf = requestAnimationFrame(frame);
            }
            catch (err) {
                console.warn("无法加载 Coopanion 鲸鱼娘桌宠 rig", err);
            }
        })();

        return () => {
            disposed = true;
            cancelAnimationFrame(raf);
            ctlRef.current?.dispose?.();
            ctlRef.current = null;
            figure?.dispose?.();
        };
    }, []);

    useEffect(() => {
        applyModeRef.current(mode);
    }, [mode]);

    return (
        <div className="pet-art pet-art-dafeiyu pet-rig-outer" aria-hidden="true">
            <div className="pet-rig pet-whale-rig" data-rig={mode} data-rig-engine="whale" data-clip-id={mode} data-mirrored={facing === "left" ? "true" : "false"}>
                <svg ref={svgRef} className="pet-whale-svg" viewBox={`${START_X - VIEW_W / 2} 0 ${VIEW_W} ${VIEW_H}`} aria-hidden="true">
                    <ellipse ref={shadowRef} className="pet-whale-shadow" cx="0" cy="0" rx="0" ry="0"/>
                    <g ref={petGRef}/>
                    <g ref={fxGRef}/>
                </svg>
            </div>
        </div>
    );
}
