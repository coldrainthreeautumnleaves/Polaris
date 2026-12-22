import { useEffect, useRef, useState } from "react";
import type { PointerEvent as ReactPointerEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { t } from "./i18n";
import dshPetIdle from "./assets/dshpet/idle.webm";
import dshPetLook from "./assets/dshpet/look.webm";
import dshPetWave from "./assets/dshpet/wave.webm";
import dshPetCheer from "./assets/dshpet/cheer.webm";
import dshPetStretch from "./assets/dshpet/stretch.webm";
import dshPetStep from "./assets/dshpet/step.webm";
import dshPetDance from "./assets/dshpet/dance.webm";
import dshPetCrouch from "./assets/dshpet/crouch.webm";
import dshPetPacing from "./assets/dshpet/pacing.webm";
import walkFrame1 from "./assets/walkcycle/walk1.png";
import walkFramePass from "./assets/walkcycle/walkpass.png";
import walkFrame2 from "./assets/walkcycle/walk2.png";
import "./pet.css";

const BUBBLE_KEYS = ["ui_390", "ui_391", "ui_392", "ui_393"] as const;
type MoveFrequency = "low" | "medium" | "high";
type PetSkin = "star" | "dafeiyu";
// The three normal walk-cycle frames face right; leftward movement mirrors them.
type WalkFacing = "front" | "left" | "right";
type PetAction = "idle" | "walk" | "pause";
type PetClipId = "idle" | "look" | "wave" | "cheer" | "stretch" | "step" | "dance" | "crouch" | "pacing";
type ActiveClip = PetClipId | "walk";
type MotionSchedule = { restMin: number; restMax: number; moveMin: number; moveMax: number };
const MOTION_SCHEDULES: Record<MoveFrequency, MotionSchedule> = {
    low: { restMin: 120_000, restMax: 300_000, moveMin: 2_000, moveMax: 4_000 },
    medium: { restMin: 20_000, restMax: 40_000, moveMin: 4_000, moveMax: 8_000 },
    high: { restMin: 8_000, restMax: 15_000, moveMin: 6_000, moveMax: 10_000 },
};
const WALK_STEP_INTERVAL_MS = 80;
const WALK_SMOOTH_TICK_MS = 40;
const CLIP_DURATION_MS = 10_042;
const WALK_FRAME_MS = 330;
const WALK_STRIDE_RATIO = 0.174;
const WALK_RAMP_MS = 250;
const WALK_FRAMES = [walkFrame1, walkFramePass, walkFrame2] as const;
const PET_CLIP_SOURCES: Record<PetClipId, string> = {
    idle: dshPetIdle,
    look: dshPetLook,
    wave: dshPetWave,
    cheer: dshPetCheer,
    stretch: dshPetStretch,
    step: dshPetStep,
    dance: dshPetDance,
    crouch: dshPetCrouch,
    pacing: dshPetPacing,
};
const IDLE_CLIP_WEIGHTS: ReadonlyArray<readonly [PetClipId, number]> = [
    ["look", 20],
    ["stretch", 14],
    ["step", 16],
    ["dance", 14],
    ["crouch", 14],
    ["pacing", 14],
    ["wave", 10],
    ["cheer", 8],
];
function isMoveFrequency(value: unknown): value is MoveFrequency {
    return value === "low" || value === "medium" || value === "high";
}
function isPetSkin(value: unknown): value is PetSkin {
    return value === "star" || value === "dafeiyu";
}
function randomBetween(min: number, max: number): number {
    return min + Math.floor(Math.random() * (max - min + 1));
}
function pickIdleClip(): PetClipId {
    let roll = Math.random() * IDLE_CLIP_WEIGHTS.reduce((total, [, weight]) => total + weight, 0);
    for (const [kind, weight] of IDLE_CLIP_WEIGHTS) {
        roll -= weight;
        if (roll < 0)
            return kind;
    }
    return "look";
}

type PointerStart = {
    x: number;
    y: number;
    dragging: boolean;
};

export default function PetApp() {
    const [mood, setMood] = useState<"idle" | "poked" | "dragging">("idle");
    const [bubble, setBubble] = useState<string | null>(null);
    const [moveFrequency, setMoveFrequency] = useState<MoveFrequency>("medium");
    const [skin, setSkin] = useState<PetSkin>("star");
    const [walkFacing, setWalkFacing] = useState<WalkFacing>("front");
    const [action, setAction] = useState<PetAction>("idle");
    const [idleClip, setIdleClip] = useState<PetClipId | null>(null);
    const [reactionClip, setReactionClip] = useState<PetClipId | null>(null);
    const [walkFrame, setWalkFrame] = useState(0);
    const directionRef = useRef<number>(Math.random() < 0.5 ? -1 : 1);
    const pointer = useRef<PointerStart | null>(null);
    const draggingRef = useRef(false);
    const pokeCount = useRef(0);
    const bubbleTimer = useRef<number | null>(null);
    const moodTimer = useRef<number | null>(null);
    const reactionTimer = useRef<number | null>(null);
    const reactionUntilRef = useRef(0);
    const idleClipRef = useRef<{ kind: PetClipId; until: number } | null>(null);
    const videoRef = useRef<HTMLVideoElement | null>(null);
    const alive = useRef(true);
    const skinRef = useRef<PetSkin>(skin);
    skinRef.current = skin;

    useEffect(() => {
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
        };
    }, []);

    useEffect(() => {
        let disposed = false;
        let unlisten: (() => void) | null = null;
        let saveTimer: number | null = null;
        let dragEndTimer: number | null = null;
        void (async () => {
            try {
                unlisten = await getCurrentWindow().onMoved(() => {
                    if (disposed || !draggingRef.current)
                        return;
                    if (saveTimer !== null)
                        window.clearTimeout(saveTimer);
                    saveTimer = window.setTimeout(() => {
                        void invoke("pet_save_position").catch(() => { });
                    }, 220);
                    if (dragEndTimer !== null)
                        window.clearTimeout(dragEndTimer);
                    dragEndTimer = window.setTimeout(() => {
                        draggingRef.current = false;
                    }, 1200);
                });
            }
            catch {
                // Position history is best-effort; the pet still works without it.
            }
        })();
        return () => {
            disposed = true;
            unlisten?.();
            if (saveTimer !== null)
                window.clearTimeout(saveTimer);
            if (dragEndTimer !== null)
                window.clearTimeout(dragEndTimer);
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
        let timer: number | null = null;
        const schedule = MOTION_SCHEDULES[moveFrequency];
        const rich = moveFrequency !== "low";
        let phase: "rest" | "move" = "move";
        let moveStartedAt = Date.now();
        let phaseUntil = moveStartedAt + randomBetween(schedule.moveMin, schedule.moveMax);
        let paused = false;
        let pauseUntil = 0;
        let nextPauseAt = Date.now() + randomBetween(2600, 4600);
        let nextIdleActAt = Date.now() + randomBetween(9000, 16000);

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
            nextIdleActAt = now + (rich ? randomBetween(4000, 8000) : 0);
            setWalkFacing("front");
            setAction("idle");
        };
        const finishIdleClip = (now: number) => {
            idleClipRef.current = null;
            setIdleClip(null);
            nextIdleActAt = now + randomBetween(12000, 22000);
        };

        idleClipRef.current = null;
        setIdleClip(null);
        directionRef.current = Math.random() < 0.5 ? -1 : 1;
        setWalkFacing(directionRef.current === -1 ? "left" : "right");
        setAction("walk");

        const tick = async () => {
            if (disposed)
                return;
            if (draggingRef.current || document.visibilityState !== "visible")
                return;
            const now = Date.now();
            if (reactionUntilRef.current > now)
                return;

            if (phase === "rest") {
                if (idleClipRef.current !== null) {
                    if (now < idleClipRef.current.until)
                        return;
                    finishIdleClip(now);
                    return;
                }
                if (now >= phaseUntil) {
                    startMove(now);
                }
                else {
                    if (rich && now >= nextIdleActAt) {
                        const kind = pickIdleClip();
                        idleClipRef.current = { kind, until: now + CLIP_DURATION_MS };
                        setIdleClip(kind);
                    }
                    return;
                }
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
                pauseUntil = now + randomBetween(1300, 2200);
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
                    step = WALK_STRIDE_RATIO * window.innerHeight * (tickMs / WALK_FRAME_MS) * ramp * settle;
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

    const showBubble = (text: string) => {
        setBubble(text);
        if (bubbleTimer.current !== null)
            window.clearTimeout(bubbleTimer.current);
        bubbleTimer.current = window.setTimeout(() => {
            if (alive.current)
                setBubble(null);
        }, 2800);
    };

    const triggerReaction = (kind: PetClipId) => {
        setReactionClip(kind);
        reactionUntilRef.current = Date.now() + CLIP_DURATION_MS;
        if (reactionTimer.current !== null)
            window.clearTimeout(reactionTimer.current);
        reactionTimer.current = window.setTimeout(() => {
            if (!alive.current)
                return;
            reactionTimer.current = null;
            reactionUntilRef.current = 0;
            setReactionClip(null);
        }, CLIP_DURATION_MS);
    };

    const poke = () => {
        const key = BUBBLE_KEYS[pokeCount.current % BUBBLE_KEYS.length];
        pokeCount.current += 1;
        setMood("poked");
        showBubble(t(key));
        if (skin === "dafeiyu")
            triggerReaction(pokeCount.current % 2 === 1 ? "wave" : "cheer");
        if (moodTimer.current !== null)
            window.clearTimeout(moodTimer.current);
        moodTimer.current = window.setTimeout(() => {
            if (alive.current)
                setMood("idle");
        }, 560);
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
        setMood("dragging");
        setAction("idle");
        setWalkFacing("front");
        idleClipRef.current = null;
        setIdleClip(null);
        if (reactionTimer.current !== null) {
            window.clearTimeout(reactionTimer.current);
            reactionTimer.current = null;
        }
        reactionUntilRef.current = 0;
        setReactionClip(null);
        setBubble(null);
        void (async () => {
            try {
                await getCurrentWindow().startDragging();
            }
            catch {
                // Window dragging is a convenience; it must never break the pet.
            }
            finally {
                if (alive.current)
                    setMood("idle");
            }
        })();
    };

    const onPointerUp = (event: ReactPointerEvent<HTMLDivElement>) => {
        const start = pointer.current;
        pointer.current = null;
        draggingRef.current = false;
        if (event.button !== 0 || !start || start.dragging)
            return;
        poke();
    };

    const hidePet = () => {
        void invoke("pet_set_visible", { visible: false }).catch(() => { });
    };

    const activeClip: ActiveClip = reactionClip ?? idleClip ?? (action === "walk" ? "walk" : "idle");

    useEffect(() => {
        if (skin !== "dafeiyu" || activeClip !== "walk") {
            setWalkFrame(0);
            return;
        }
        setWalkFrame(0);
        const timer = window.setInterval(() => {
            setWalkFrame((frame) => (frame + 1) % WALK_FRAMES.length);
        }, WALK_FRAME_MS);
        return () => window.clearInterval(timer);
    }, [activeClip, skin]);

    useEffect(() => {
        const video = videoRef.current;
        if (!video)
            return;
        video.playbackRate = 1;
        void video.play().catch(() => { });
    }, [activeClip, skin]);

    return (<main className="pet-shell" data-mood={mood} data-action={action} data-skin={skin} data-clip={activeClip} data-facing={walkFacing}>
      <div className={`pet-bubble${bubble ? " pet-bubble-show" : ""}`} role="status" aria-live="polite">
        {bubble}
      </div>
      <button type="button" className="pet-hide" aria-label={t("ui_394")} title={t("ui_394")} onClick={hidePet}>
        <svg viewBox="0 0 24 24" width="12" height="12" aria-hidden="true">
          <path d="M6 6l12 12M18 6L6 18" fill="none" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round"/>
        </svg>
      </button>
      <div
        className="pet-sprite"
        role="button"
        tabIndex={0}
        aria-label={t("ui_395")}
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={onPointerUp}
        onPointerCancel={() => { pointer.current = null; draggingRef.current = false; }}
        onKeyDown={(event) => {
            if (event.key === "Enter" || event.key === " ") {
                event.preventDefault();
                poke();
            }
        }}
      >
        {skin === "dafeiyu" ? (activeClip === "walk" ? (<img className={`pet-art pet-art-dafeiyu pet-art-walk${walkFacing === "left" ? " pet-art-flipped" : ""}`} src={WALK_FRAMES[walkFrame]} alt="" draggable={false}/>) : (<video key={activeClip} ref={videoRef} className="pet-art pet-art-dafeiyu pet-art-clip" src={PET_CLIP_SOURCES[activeClip]} autoPlay muted loop={activeClip === "idle"} playsInline preload="auto" aria-hidden="true" draggable={false}/>)) : (<svg viewBox="0 0 200 200" className="pet-art" aria-hidden="true">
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
