import { useEffect, useRef, useState } from "react";
import type { CSSProperties, PointerEvent as ReactPointerEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { t } from "./i18n";
import { DafeiyuWhaleRig, type WhaleRigMode } from "./DafeiyuWhaleRig";
import "./pet.css";

const BUBBLE_KEYS = ["ui_390", "ui_391", "ui_392", "ui_393"] as const;
type MoveFrequency = "low" | "medium" | "high";
type PetSkin = "star" | "dafeiyu";
// The rig is drawn facing right; leftward movement mirrors it.
type WalkFacing = "front" | "left" | "right";
type PetAction = "idle" | "walk" | "pause";
type PetClipId = "wave" | "cheer";
type PetMood = "idle" | "poked" | "dragging" | "falling" | "landed";
type FallLevel = "soft" | "medium" | "hard" | "extreme";
type FallImpact = { height: number; ratio: number; speed: number; level: FallLevel; settleMs: number; spinRevolutions?: number };
const FALL_RIG: Record<FallLevel, WhaleRigMode> = { soft: "bump", medium: "hurt", hard: "cry", extreme: "dizzy" };
const FALL_BUBBLE: Record<FallLevel, string> = { soft: "ui_491", medium: "ui_492", hard: "ui_493", extreme: "ui_494" };
type DragState = { active: boolean; done: boolean; revolutions: number; signedDegrees: number; direction: number };
type DragSpin = { revolutions: number; signedDegrees: number; direction: -1 | 0 | 1 };
const ZERO_SPIN: DragSpin = { revolutions: 0, signedDegrees: 0, direction: 0 };
// 0 = held normally; 1..4 = increasingly many circles while held.
const SPIN_LINES = ["ui_495", "ui_496", "ui_497", "ui_498", "ui_499"] as const;
const SPEECH_BY_RIG: Partial<Record<WhaleRigMode, string>> = {
    walk: "ui_501",
    look: "ui_502",
    wave: "ui_503",
    talk: "ui_504",
    cheer: "ui_505",
    error: "ui_506",
};
function spinTier(revolutions: number): 0 | 1 | 2 | 3 | 4 {
    if (revolutions >= 2.25)
        return 4;
    if (revolutions >= 1.4)
        return 3;
    if (revolutions >= 0.7)
        return 2;
    if (revolutions >= 0.18)
        return 1;
    return 0;
}
function fallBubbleKey(impact: FallImpact): string {
    if (impact.level === "extreme") {
        const spins = impact.spinRevolutions ?? 0;
        if (spins >= 2.25)
            return "ui_499";
        if (spins >= 1.4)
            return "ui_498";
    }
    return FALL_BUBBLE[impact.level];
}
const FALL_FALLBACK: Record<FallLevel, FallImpact> = {
    soft: { height: 0, ratio: 0, speed: 0, level: "soft", settleMs: 500 },
    medium: { height: 0, ratio: 0.5, speed: 0, level: "medium", settleMs: 1600 },
    hard: { height: 0, ratio: 1.1, speed: 0, level: "hard", settleMs: 2800 },
    extreme: { height: 0, ratio: 1.7, speed: 0, level: "extreme", settleMs: 3400 },
};
type DialogueState = "idle" | "listening" | "thinking" | "talking" | "done" | "error" | "waiting";
type MotionSchedule = { restMin: number; restMax: number; moveMin: number; moveMax: number };
const MOTION_SCHEDULES: Record<MoveFrequency, MotionSchedule> = {
    low: { restMin: 120_000, restMax: 300_000, moveMin: 2_000, moveMax: 4_000 },
    medium: { restMin: 20_000, restMax: 40_000, moveMin: 4_000, moveMax: 8_000 },
    high: { restMin: 8_000, restMax: 15_000, moveMin: 6_000, moveMax: 10_000 },
};
const WALK_STEP_INTERVAL_MS = 80;
const WALK_SMOOTH_TICK_MS = 20;
const CLIP_DURATIONS: Record<PetClipId, number> = {
    wave: 2_200,
    cheer: 2_600,
};
const clipDuration = (kind: PetClipId) => CLIP_DURATIONS[kind];
// 走路的窗口移动速度（约 0.30 倍窗口高度/秒），与 GPT 步行帧的步频相配。
const WALK_SPEED_RATIO = 0.30;
const WALK_RAMP_MS = 250;
// 对话联动：用户的输入、模型的思考/回复、完成、等待审批和失败，分别驱动
// 大肥鱼的动作。完成/失败反馈播放结束后自动回到 idle。
const DIALOGUE_RIG: Record<Exclude<DialogueState, "idle">, WhaleRigMode> = {
    listening: "wave",
    thinking: "look",
    talking: "talk",
    done: "cheer",
    error: "error",
    waiting: "look",
};
const DIALOGUE_SHEET: Record<Exclude<DialogueState, "idle">, string> = {
    listening: "wave",
    thinking: "look",
    talking: "talk",
    done: "cheer",
    error: "error",
    waiting: "look",
};
const DIALOGUE_FEEDBACK_MS = { done: 2_600, error: 2_600 } as const;
function isMoveFrequency(value: unknown): value is MoveFrequency {
    return value === "low" || value === "medium" || value === "high";
}
function isPetSkin(value: unknown): value is PetSkin {
    return value === "star" || value === "dafeiyu";
}
function isDialogueState(value: unknown): value is DialogueState {
    return value === "idle" || value === "listening" || value === "thinking" || value === "talking" || value === "done" || value === "error" || value === "waiting";
}
function randomBetween(min: number, max: number): number {
    return min + Math.floor(Math.random() * (max - min + 1));
}
function normalizeFallImpact(value: unknown): FallImpact {
    if (!value || typeof value !== "object")
        return FALL_FALLBACK.soft;
    const raw = value as Partial<FallImpact>;
    const level: FallLevel = raw.level === "soft" || raw.level === "medium" || raw.level === "hard" || raw.level === "extreme" ? raw.level : "soft";
    return {
        ...FALL_FALLBACK[level],
        ...raw,
        level,
        settleMs: typeof raw.settleMs === "number" && raw.settleMs >= 300 ? raw.settleMs : FALL_FALLBACK[level].settleMs,
        spinRevolutions: typeof raw.spinRevolutions === "number" && Number.isFinite(raw.spinRevolutions) ? Math.max(0, Math.abs(raw.spinRevolutions)) : 0,
    };
}

/** Polaris's own landing FX, kept sparse: one ring, fewer dust/sweat/stars/tears, and a small dizzy orbit. */
function FallFx({ impact }: { impact: FallImpact }) {
    const level = impact.level;
    const hard = level === "hard" || level === "extreme";
    const spins = impact.spinRevolutions ?? 0;
    const orbitCount = level === "extreme" ? (spins >= 2.25 ? 7 : spins >= 1.4 ? 5 : 3) : 0;
    const orbitPositions = orbitCount >= 7 ? [1, 2, 3, 4, 5, 6, 7] : orbitCount >= 5 ? [1, 2, 3, 4, 5] : [1, 3, 5];
    const orbitSpeed = Math.max(1.2, 2.4 - spins * 0.4);
    const emote = level === "medium" ? "＞﹏＜" : level === "hard" ? "T﹏T" : spins >= 1.4 ? "＠﹏＠" : "＠_＠";
    return (
        <div className={`pet-fall-fx pet-fall-fx-${level}`} aria-hidden="true" style={{ "--dizzy-speed": `${orbitSpeed}s` } as CSSProperties}>
            <i className="pet-fall-ring pet-fall-ring-1"/>
            {level !== "soft" && (
                <>
                    {[1, 2, 3].map((n) => <i key={`dust-${n}`} className={`pet-fall-dust pet-fall-dust-${n}`}/>)}
                    <i className="pet-fall-sweat pet-fall-sweat-1"/>
                </>
            )}
            {hard && (
                <>
                    {[1, 2, 3].map((n) => <i key={`star-${n}`} className={`pet-fall-star pet-fall-star-${n}`}/>)}
                    {[1, 2].map((n) => <i key={`tear-${n}`} className={`pet-fall-tear pet-fall-tear-${n}`}/>)}
                    <i className="pet-fall-ache pet-fall-ache-1"/>
                </>
            )}
            {level === "extreme" && (
                <span className="pet-fall-orbit">
                    {orbitPositions.map((n) => <i key={`orbit-${n}`} className={`pet-fall-orbit-star pet-fall-orbit-star-${n}`}/>)}
                </span>
            )}
            {level !== "soft" && (
                <span className="pet-fall-emote">{emote}</span>
            )}
        </div>
    );
}

/** Polaris's own spin FX while the pet is swung in circles during a drag. */
function SpinFx({ spin }: { spin: DragSpin }) {
    const revs = spin.revolutions;
    const spinPositions = revs >= 1.4 ? [1, 2, 3, 4, 5] : [1, 3, 5];
    const speed = Math.max(0.8, 1.6 - Math.min(0.7, revs * 0.25));
    const tilt = Math.min(14, revs * 6) * (spin.direction < 0 ? -1 : 1);
    const emote = revs >= 0.7 ? "＠_＠" : "◕﹏◕";
    return (
        <div className={`pet-spin-fx${spin.direction < 0 ? " pet-spin-fx-reverse" : ""}`} aria-hidden="true" style={{ "--spin-speed": `${speed}s`, "--spin-tilt": `${tilt}deg` } as CSSProperties}>
            <span className="pet-spin-halo"/>
            <span className="pet-spin-orbit">
                {spinPositions.map((n) => <i key={`spin-star-${n}`} className={`pet-spin-star pet-spin-star-${n}`}/>)}
            </span>
            {revs >= 0.7 ? <span className="pet-spin-emote">{emote}</span> : null}
        </div>
    );
}

/** Polaris's own quiet beauty layer for both skins: a soft halo + just three tiny stardust glints. */
function PetBeautyFx() {
    return (
        <div className="pet-beauty" aria-hidden="true">
            <span className="pet-beauty-aura"/>
            {[1, 2, 3].map((n) => <i key={`beauty-spark-${n}`} className={`pet-beauty-spark pet-beauty-spark-${n}`}/>)}
        </div>
    );
}

type PointerStart = {
    x: number;
    y: number;
    dragging: boolean;
};

export default function PetApp() {
    const [mood, setMood] = useState<PetMood>("idle");
    const [bubble, setBubble] = useState<string | null>(null);
    const [moveFrequency, setMoveFrequency] = useState<MoveFrequency>("medium");
    const [skin, setSkin] = useState<PetSkin>("star");
    const [walkFacing, setWalkFacing] = useState<WalkFacing>("front");
    const [action, setAction] = useState<PetAction>("idle");
    const [dialogueMode, setDialogueMode] = useState<DialogueState>("idle");
    const [reactionClip, setReactionClip] = useState<PetClipId | null>(null);
    const [fallImpact, setFallImpact] = useState<FallImpact | null>(null);
    const [dragSpin, setDragSpin] = useState<DragSpin>(ZERO_SPIN);
    const directionRef = useRef<number>(Math.random() < 0.5 ? -1 : 1);
    const pointer = useRef<PointerStart | null>(null);
    const draggingRef = useRef(false);
    const fallingRef = useRef(false);
    const recoveringRef = useRef(false);
    const dragSpinRef = useRef<DragSpin>(ZERO_SPIN);
    const spokenModeRef = useRef<WhaleRigMode | null>(null);
    const pokeCount = useRef(0);
    const bubbleTimer = useRef<number | null>(null);
    const moodTimer = useRef<number | null>(null);
    const reactionTimer = useRef<number | null>(null);
    const dialogueTimer = useRef<number | null>(null);
    const dialogueHoldTimer = useRef<number | null>(null);
    const dialogueSinceRef = useRef(0);
    const pendingDialogueRef = useRef<DialogueState | null>(null);
    const reactionUntilRef = useRef(0);
    const dialogueRef = useRef<DialogueState>("idle");
    const alive = useRef(true);
    const skinRef = useRef<PetSkin>(skin);
    skinRef.current = skin;

    useEffect(() => {
        alive.current = true;
        document.documentElement.classList.add("pet-document");
        document.body.classList.add("pet-document");
        const hideMenu = (event: MouseEvent) => event.preventDefault();
        document.addEventListener("contextmenu", hideMenu);
        return () => {
            alive.current = false;
            document.documentElement.classList.remove("pet-document");
            document.body.classList.remove("pet-document");
            document.removeEventListener("contextmenu", hideMenu);
            if (bubbleTimer.current !== null)
                window.clearTimeout(bubbleTimer.current);
            if (moodTimer.current !== null)
                window.clearTimeout(moodTimer.current);
            if (reactionTimer.current !== null)
                window.clearTimeout(reactionTimer.current);
            if (dialogueTimer.current !== null)
                window.clearTimeout(dialogueTimer.current);
            if (dialogueHoldTimer.current !== null)
                window.clearTimeout(dialogueHoldTimer.current);
        };
    }, []);

    useEffect(() => {
        let disposed = false;
        let unlistenLand: (() => void) | null = null;
        void (async () => {
            try {
                unlistenLand = await listen<unknown>("pet-landed", (event) => {
                    if (disposed)
                        return;
                    fallingRef.current = false;
                    if (draggingRef.current)
                        return;
                    const impact = normalizeFallImpact(event.payload);
                    if (moodTimer.current !== null) {
                        window.clearTimeout(moodTimer.current);
                        moodTimer.current = null;
                    }
                    recoveringRef.current = true;
                    setFallImpact(impact);
                    setMood("landed");
                    setBubble(t(fallBubbleKey(impact)));
                    if (bubbleTimer.current !== null)
                        window.clearTimeout(bubbleTimer.current);
                    bubbleTimer.current = window.setTimeout(() => {
                        bubbleTimer.current = null;
                        if (alive.current)
                            setBubble(null);
                    }, Math.min(5600, impact.settleMs + 500));
                    moodTimer.current = window.setTimeout(() => {
                        moodTimer.current = null;
                        if (!alive.current)
                            return;
                        recoveringRef.current = false;
                        setFallImpact(null);
                        setMood((current) => current === "landed" ? "idle" : current);
                    }, impact.settleMs);
                });
            }
            catch {
                // Landing animation is best-effort; the window itself has already landed.
            }
        })();
        return () => {
            disposed = true;
            unlistenLand?.();
        };
    }, []);

    useEffect(() => {
        let disposed = false;
        let unlisten: (() => void) | null = null;
        let unlistenSkin: (() => void) | null = null;
        void (async () => {
            try {
                const state = await invoke<{ moveFrequency?: string; skin?: string }>("pet_get_state");
                if (!disposed && isMoveFrequency(state.moveFrequency))
                    setMoveFrequency(state.moveFrequency);
                if (!disposed && isPetSkin(state.skin))
                    setSkin(state.skin);
            }
            catch {
                // Keep the medium default if the saved state cannot be read.
            }
            try {
                unlisten = await listen<string>("pet-motion-changed", (event) => {
                    if (!disposed && isMoveFrequency(event.payload))
                        setMoveFrequency(event.payload);
                });
                unlistenSkin = await listen<string>("pet-skin-changed", (event) => {
                    if (!disposed && isPetSkin(event.payload))
                        setSkin(event.payload);
                });
                if (disposed) {
                    unlisten();
                    unlistenSkin();
                }
            }
            catch {
                // The setting still applies after reopening if events are unavailable.
            }
        })();
        return () => {
            disposed = true;
            unlisten?.();
            unlistenSkin?.();
        };
    }, []);

    useEffect(() => {
        let disposed = false;
        let unlisten: (() => void) | null = null;
        const applyDialogue = (next: DialogueState) => {
            if (dialogueTimer.current !== null) {
                window.clearTimeout(dialogueTimer.current);
                dialogueTimer.current = null;
            }
            // 用户刚发消息时，先让“倾听”的挥手露脸一会儿；即使模型很快开始流式输出，
            // 也不会在下一帧就被思考/说话动作盖掉。
            const holdListening = dialogueRef.current === "listening"
                && (next === "thinking" || next === "talking")
                && Date.now() - dialogueSinceRef.current < 900;
            if (holdListening) {
                pendingDialogueRef.current = next;
                if (dialogueHoldTimer.current === null) {
                    dialogueHoldTimer.current = window.setTimeout(() => {
                        dialogueHoldTimer.current = null;
                        const pending = pendingDialogueRef.current;
                        pendingDialogueRef.current = null;
                        if (alive.current && pending !== null && dialogueRef.current === "listening")
                            applyDialogue(pending);
                    }, 900 - (Date.now() - dialogueSinceRef.current));
                }
                return;
            }
            pendingDialogueRef.current = null;
            if (dialogueHoldTimer.current !== null) {
                window.clearTimeout(dialogueHoldTimer.current);
                dialogueHoldTimer.current = null;
            }
            dialogueSinceRef.current = Date.now();
            dialogueRef.current = next;
            setDialogueMode(next);
            if (next === "idle") {
                setWalkFacing("front");
                return;
            }
            // 对话动作优先：停止走动并转向正面，避免边跑边挥手/说话。
            setAction("idle");
            setWalkFacing("front");
            if (next === "done" || next === "error") {
                // 完成/失败给一次短暂反馈，然后自动回到待机。
                dialogueTimer.current = window.setTimeout(() => {
                    if (!alive.current)
                        return;
                    dialogueTimer.current = null;
                    dialogueRef.current = "idle";
                    setDialogueMode("idle");
                }, DIALOGUE_FEEDBACK_MS[next]);
            }
        };
        void (async () => {
            try {
                unlisten = await listen<string>("pet-dialogue-changed", (event) => {
                    if (!disposed && isDialogueState(event.payload))
                        applyDialogue(event.payload);
                });
                if (disposed)
                    unlisten();
            }
            catch {
                // The pet still works if event delivery is unavailable.
            }
        })();
        return () => {
            disposed = true;
            unlisten?.();
        };
    }, []);

    useEffect(() => {
        let disposed = false;
        let timer: number | null = null;
        const schedule = MOTION_SCHEDULES[moveFrequency];
        const rich = moveFrequency !== "low";
        let phase: "rest" | "move" = "move";
        let moveStartedAt = Date.now();
        let phaseUntil = moveStartedAt + randomBetween(schedule.moveMin, schedule.moveMax);
        let paused = false;
        let pauseUntil = 0;
        let nextPauseAt = Date.now() + randomBetween(2600, 4600);

        const startMove = (now: number) => {
            phase = "move";
            phaseUntil = now + randomBetween(schedule.moveMin, schedule.moveMax);
            moveStartedAt = now;
            directionRef.current = Math.random() < 0.5 ? -1 : 1;
            paused = false;
            nextPauseAt = now + randomBetween(2600, 4600);
            setWalkFacing(directionRef.current === -1 ? "left" : "right");
            setAction("walk");
        };
        const enterRest = (now: number) => {
            phase = "rest";
            phaseUntil = now + randomBetween(schedule.restMin, schedule.restMax);
            paused = false;
            setWalkFacing("front");
            setAction("idle");
        };

        directionRef.current = Math.random() < 0.5 ? -1 : 1;
        setWalkFacing(directionRef.current === -1 ? "left" : "right");
        setAction("walk");

        const tick = async () => {
            if (disposed)
                return;
            if (draggingRef.current || fallingRef.current || recoveringRef.current || document.visibilityState !== "visible")
                return;
            const now = Date.now();
            if (reactionUntilRef.current > now)
                return;
            if (dialogueRef.current !== "idle")
                return;
            // 对话结束后恢复走动/停步状态（走路的节拍仍由上方的 phase/paused 管理）。
            if (phase === "rest") {
                setWalkFacing("front");
                setAction("idle");
            }
            else if (paused) {
                setWalkFacing("front");
                setAction("pause");
            }
            else {
                setWalkFacing(directionRef.current === -1 ? "left" : "right");
                setAction("walk");
            }

            if (phase === "rest") {
                if (now >= phaseUntil) {
                    startMove(now);
                }
                return;
            }

            if (now >= phaseUntil) {
                enterRest(now);
                return;
            }
            if (paused) {
                if (now < pauseUntil)
                    return;
                paused = false;
                moveStartedAt = now;
                setWalkFacing(directionRef.current === -1 ? "left" : "right");
                setAction("walk");
                nextPauseAt = now + randomBetween(2600, 4600);
            }
            else if (rich && now >= nextPauseAt) {
                paused = true;
                pauseUntil = now + randomBetween(2600, 4600);
                setWalkFacing("front");
                setAction("pause");
                return;
            }

            try {
                const direction = directionRef.current;
                const tickMs = skinRef.current === "dafeiyu" ? WALK_SMOOTH_TICK_MS : WALK_STEP_INTERVAL_MS;
                let step = 2;
                if (skinRef.current === "dafeiyu") {
                    const ramp = Math.min(1, Math.max(0, (now - moveStartedAt) / WALK_RAMP_MS));
                    const settle = Math.min(1, Math.max(0.2, (phaseUntil - now) / WALK_RAMP_MS));
                    step = WALK_SPEED_RATIO * window.innerHeight * (tickMs / 1000) * ramp * settle;
                }
                if (step >= 0.35) {
                    const nextDirection = await invoke<number>("pet_walk_step", { direction, step });
                    if (disposed || draggingRef.current)
                        return;
                    if (nextDirection === 1 || nextDirection === -1) {
                        setWalkFacing(direction === -1 ? "left" : "right");
                        directionRef.current = nextDirection;
                    }
                }
            }
            catch {
                // Walking is optional; the pet stays usable if the window cannot move.
            }
        };
        const scheduleNextTick = () => {
            if (disposed)
                return;
            const interval = skinRef.current === "dafeiyu" ? WALK_SMOOTH_TICK_MS : WALK_STEP_INTERVAL_MS;
            timer = window.setTimeout(() => {
                void tick().finally(scheduleNextTick);
            }, interval);
        };
        scheduleNextTick();
        return () => {
            disposed = true;
            if (timer !== null)
                window.clearTimeout(timer);
        };
    }, [moveFrequency]);

    const showBubble = (text: string, duration = 2800) => {
        setBubble(text);
        if (bubbleTimer.current !== null)
            window.clearTimeout(bubbleTimer.current);
        bubbleTimer.current = window.setTimeout(() => {
            if (alive.current)
                setBubble(null);
        }, duration);
    };

    const triggerReaction = (kind: PetClipId) => {
        setReactionClip(kind);
        const duration = clipDuration(kind);
        reactionUntilRef.current = Date.now() + duration;
        if (reactionTimer.current !== null)
            window.clearTimeout(reactionTimer.current);
        reactionTimer.current = window.setTimeout(() => {
            if (!alive.current)
                return;
            reactionTimer.current = null;
            reactionUntilRef.current = 0;
            setReactionClip(null);
        }, duration);
    };

    const poke = () => {
        const key = BUBBLE_KEYS[pokeCount.current % BUBBLE_KEYS.length];
        pokeCount.current += 1;
        if (moodTimer.current !== null) {
            window.clearTimeout(moodTimer.current);
            moodTimer.current = null;
        }
        recoveringRef.current = false;
        setFallImpact(null);
        setMood("poked");
        showBubble(t(key));
        if (skin === "dafeiyu")
            triggerReaction(pokeCount.current % 2 === 1 ? "wave" : "cheer");
        moodTimer.current = window.setTimeout(() => {
            moodTimer.current = null;
            if (alive.current)
                setMood("idle");
        }, 560);
    };

    const finishDrag = (spinRevolutions: number) => {
        draggingRef.current = false;
        recoveringRef.current = false;
        setFallImpact(null);
        setDragSpin(ZERO_SPIN);
        dragSpinRef.current = ZERO_SPIN;
        if (moodTimer.current !== null) {
            window.clearTimeout(moodTimer.current);
            moodTimer.current = null;
        }
        if (!alive.current)
            return;
        fallingRef.current = true;
        setMood("falling");
        setAction("idle");
        setWalkFacing("front");
        showBubble(t("ui_500"), 1500);
        void invoke<boolean>("pet_start_fall", { spinRevolutions }).then((landed) => {
            if (!alive.current)
                return;
            if (!landed && fallingRef.current) {
                fallingRef.current = false;
                setMood((current) => current === "falling" ? "idle" : current);
            }
        }).catch(() => {
            if (!alive.current)
                return;
            fallingRef.current = false;
            setMood((current) => current === "falling" ? "idle" : current);
        });
    };

    const onPointerDown = (event: ReactPointerEvent<HTMLDivElement>) => {
        if (event.button !== 0)
            return;
        pointer.current = { x: event.screenX, y: event.screenY, dragging: false };
    };

    const onPointerMove = (event: ReactPointerEvent<HTMLDivElement>) => {
        const start = pointer.current;
        if (!start || start.dragging)
            return;
        if (Math.hypot(event.screenX - start.x, event.screenY - start.y) < 4)
            return;
        start.dragging = true;
        draggingRef.current = true;
        fallingRef.current = false;
        // Grabbing her in mid-air stops an in-flight fall; she stays where the pointer holds her.
        void invoke("pet_cancel_fall").catch(() => { });
        if (moodTimer.current !== null) {
            window.clearTimeout(moodTimer.current);
            moodTimer.current = null;
        }
        recoveringRef.current = false;
        setFallImpact(null);
        setMood("dragging");
        setAction("idle");
        setWalkFacing("front");
        if (reactionTimer.current !== null) {
            window.clearTimeout(reactionTimer.current);
            reactionTimer.current = null;
        }
        reactionUntilRef.current = 0;
        setReactionClip(null);
        if (bubbleTimer.current !== null) {
            window.clearTimeout(bubbleTimer.current);
            bubbleTimer.current = null;
        }
        setDragSpin(ZERO_SPIN);
        dragSpinRef.current = ZERO_SPIN;
        showBubble(t(SPIN_LINES[0]), 8000);
        void (async () => {
            let released = false;
            try {
                // A Rust worker follows the real pointer with direct Win32 calls, so the
                // drag stays smooth while live spin progress and release are polled here.
                await invoke("pet_drag_start");
                let lastUiAt = 0;
                let lastTier: 0 | 1 | 2 | 3 | 4 = 0;
                while (alive.current && draggingRef.current && !released) {
                    const state = await invoke<DragState>("pet_drag_state");
                    if (!state || typeof state !== "object")
                        break;
                    if (state.done) {
                        released = true;
                        dragSpinRef.current = {
                            revolutions: Math.max(0, state.revolutions),
                            signedDegrees: state.signedDegrees,
                            direction: state.direction > 0 ? 1 : state.direction < 0 ? -1 : 0,
                        };
                        break;
                    }
                    if (state.active) {
                        const revolutions = Math.max(0, state.revolutions);
                        const spin: DragSpin = {
                            revolutions,
                            signedDegrees: state.signedDegrees,
                            direction: state.direction > 0 ? 1 : state.direction < 0 ? -1 : 0,
                        };
                        dragSpinRef.current = spin;
                        const tier = spinTier(revolutions);
                        let tierChanged = false;
                        if (tier !== lastTier) {
                            tierChanged = true;
                            lastTier = tier;
                            showBubble(t(SPIN_LINES[tier]), 8000);
                        }
                        const now = performance.now();
                        if (now - lastUiAt >= 60 || tierChanged) {
                            lastUiAt = now;
                            setDragSpin(spin);
                        }
                    }
                    await new Promise((resolve) => window.setTimeout(resolve, 24));
                }
            }
            catch {
                // If release detection is unavailable, do not drop while the mouse may still be held.
            }
            if (!alive.current)
                return;
            if (released) {
                finishDrag(dragSpinRef.current.revolutions);
            }
            else {
                draggingRef.current = false;
                setDragSpin(ZERO_SPIN);
                dragSpinRef.current = ZERO_SPIN;
                setMood("idle");
            }
        })();
    };

    const onPointerUp = (event: ReactPointerEvent<HTMLDivElement>) => {
        const start = pointer.current;
        pointer.current = null;
        if (!start || event.button !== 0)
            return;
        if (start.dragging) {
            // A native drag is in progress; the button-poll loop starts gravity after release.
            return;
        }
        poke();
    };

    const onPointerCancel = () => {
        const start = pointer.current;
        pointer.current = null;
        if (!start)
            return;
        // A native drag is finished by the release-poll loop, not by pointercancel.
    };

    const hidePet = () => {
        void invoke("pet_set_visible", { visible: false }).catch(() => { });
    };

    const dialogueClip = dialogueMode === "idle" ? null : DIALOGUE_SHEET[dialogueMode];
    const activeClip = reactionClip ?? dialogueClip ?? (action === "walk" ? "walk" : "idle");
    const fallRig: WhaleRigMode | null = mood === "landed" && fallImpact ? FALL_RIG[fallImpact.level] : null;
    const spinActive = mood === "dragging" && dragSpin.revolutions >= 0.12;
    const spinDizzy = mood === "dragging" && dragSpin.revolutions >= 0.6;
    const rigMode: WhaleRigMode = mood === "falling" ? "dragging" : mood === "dragging" ? (spinDizzy ? "dizzy" : "dragging") : reactionClip ?? (dialogueMode !== "idle" ? DIALOGUE_RIG[dialogueMode] : fallRig ?? (mood === "poked" ? "poked" : action === "walk" ? "walk" : "idle"));
    const fallStrength = fallImpact ? Math.min(1.6, Math.max(0.3, fallImpact.ratio)) : 0.3;
    const spinStrength = Math.min(1, Math.max(0, dragSpin.revolutions / 2.25));

    // Every expressive state has its own short line (poke, dragging, spinning and landing
    // bubbles are handled where those actions start so they are not overwritten here).
    useEffect(() => {
        if ((mood === "idle" || mood === "poked") && reactionClip === null) {
            const key = SPEECH_BY_RIG[rigMode];
            if (key && spokenModeRef.current !== rigMode)
                showBubble(t(key), 2300);
        }
        spokenModeRef.current = rigMode;
    }, [rigMode, mood, reactionClip]);

    return (<main className="pet-shell" data-mood={mood} data-action={action} data-skin={skin} data-clip={activeClip} data-dialogue={dialogueMode} data-facing={walkFacing} data-impact={fallImpact?.level ?? "none"} data-spin={dragSpin.revolutions >= 0.12 ? "true" : "false"} data-spin-tier={spinTier(dragSpin.revolutions)} style={{ "--fall-impact": fallStrength, "--spin-strength": spinStrength, "--spin-angle": `${dragSpin.signedDegrees}deg` } as CSSProperties}>
      <div className={`pet-bubble${bubble ? " pet-bubble-show" : ""}`} role="status" aria-live="polite">
        {bubble}
      </div>
      <button type="button" className="pet-hide" aria-label={t("ui_394")} title={t("ui_394")} onClick={hidePet}>
        <svg viewBox="0 0 24 24" width="12" height="12" aria-hidden="true">
          <path d="M6 6l12 12M18 6L6 18" fill="none" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round"/>
        </svg>
      </button>
      {fallImpact ? <FallFx impact={fallImpact}/> : null}
      {mood === "dragging" && spinActive ? <SpinFx spin={dragSpin}/> : null}
      <PetBeautyFx/>
      <div
        className="pet-sprite"
        role="button"
        tabIndex={0}
        aria-label={t("ui_395")}
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={onPointerUp}
        onPointerCancel={onPointerCancel}
        onKeyDown={(event) => {
            if (event.key === "Enter" || event.key === " ") {
                event.preventDefault();
                poke();
            }
        }}
      >
        {skin === "dafeiyu" ? (<DafeiyuWhaleRig mode={rigMode} facing={walkFacing}/>) : (<svg viewBox="0 0 200 200" className="pet-art" aria-hidden="true">
          <defs>
            <radialGradient id="pet-glow" cx="50%" cy="46%" r="55%">
              <stop offset="0%" stopColor="#fff5c7" stopOpacity="0.95"/>
              <stop offset="70%" stopColor="#a8c4ff" stopOpacity="0.45"/>
              <stop offset="100%" stopColor="#8ea7ff" stopOpacity="0"/>
            </radialGradient>
            <linearGradient id="pet-body" x1="0" y1="0" x2="1" y2="1">
              <stop offset="0%" stopColor="#fffdf0"/>
              <stop offset="45%" stopColor="#ffe7a8"/>
              <stop offset="100%" stopColor="#9bb9ff"/>
            </linearGradient>
            <radialGradient id="pet-cheek" cx="50%" cy="50%" r="50%">
              <stop offset="0%" stopColor="#ff8fa8" stopOpacity="0.62"/>
              <stop offset="100%" stopColor="#ff8fa8" stopOpacity="0"/>
            </radialGradient>
          </defs>
          <ellipse cx="100" cy="176" rx="48" ry="7" fill="#3b4f91" opacity="0.16" className="pet-shadow"/>
          <circle cx="100" cy="98" r="86" fill="url(#pet-glow)" className="pet-glow"/>
          <g className="pet-body-group">
            <path
              d="M100 22 L116 65 L160 44 L144 88 L186 100 L144 112 L160 156 L116 136 L100 178 L84 136 L40 156 L56 112 L14 100 L56 88 L40 44 L84 65 Z"
              fill="url(#pet-body)"
              stroke="url(#pet-body)"
              strokeWidth="10"
              strokeLinejoin="round"
            />
            <path d="M100 42 L111 76 L147 60 L133 93 L164 100 L133 107 L147 140 L111 124 L100 158 L89 124 L53 140 L67 107 L36 100 L67 93 L53 60 L89 76 Z"
              fill="none" stroke="#ffffff" strokeOpacity="0.45" strokeWidth="2.2" strokeLinejoin="round"/>
            <g className="pet-eyes">
              <ellipse cx="77" cy="98" rx="6.5" ry="8.5" fill="#33446e"/>
              <ellipse cx="123" cy="98" rx="6.5" ry="8.5" fill="#33446e"/>
              <circle cx="75" cy="95" r="2.1" fill="#ffffff"/>
              <circle cx="121" cy="95" r="2.1" fill="#ffffff"/>
            </g>
            <ellipse cx="61" cy="116" rx="13" ry="7" fill="url(#pet-cheek)"/>
            <ellipse cx="139" cy="116" rx="13" ry="7" fill="url(#pet-cheek)"/>
            <path d="M91 113 Q100 124 109 113" fill="none" stroke="#3f4f78" strokeWidth="3" strokeLinecap="round"/>
            <path d="M82 74 Q100 62 118 74" fill="none" stroke="#ffffff" strokeOpacity="0.75" strokeWidth="3" strokeLinecap="round"/>
            <circle cx="46" cy="39" r="3.4" fill="#fff6c8" className="pet-spark pet-spark-one"/>
            <circle cx="158" cy="53" r="2.6" fill="#fff6c8" className="pet-spark pet-spark-two"/>
            <circle cx="154" cy="163" r="2.2" fill="#c5d4ff" className="pet-spark pet-spark-three"/>
          </g>
        </svg>)}
      </div>
    </main>);
}
