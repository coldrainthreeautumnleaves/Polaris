import { useEffect, useRef } from "react";
import rigAtlas from "./assets/walkcycle/walkpass.png";

export type MeshRigMode = "idle" | "walk" | "look" | "wave" | "cheer" | "stretch" | "step" | "dance" | "crouch" | "pacing" | "poked" | "dragging";
type RigFacing = "front" | "left" | "right";

const W = 503;
const H = 620;
const COLS = 50;
const ROWS = 62;
const VERTEX_COUNT = (COLS + 1) * (ROWS + 1);

const BONES = [
    "root", "head",
    "armLU", "armLD", "armRU", "armRD",
    "legLU", "legLD", "legLF", "legRU", "legRD", "legRF",
    "tail",
] as const;
type BoneName = (typeof BONES)[number];
const BONE_INDEX: Record<BoneName, number> = Object.fromEntries(BONES.map((name, index) => [name, index])) as Record<BoneName, number>;
const BONE_COUNT = BONES.length;
const PARENT: number[] = [-1, 0, 0, 2, 0, 4, 0, 6, 7, 0, 9, 10, 0];

type Vec2 = [number, number];
const PIVOTS: Record<BoneName, Vec2> = {
    root: [250, 600],
    head: [245, 350],
    armLU: [212, 392],
    armLD: [185, 426],
    armRU: [318, 393],
    armRD: [342, 409],
    legLU: [225, 535],
    legLD: [225, 552],
    legLF: [223, 576],
    legRU: [280, 535],
    legRD: [285, 552],
    legRF: [288, 576],
    tail: [155, 465],
};

const RAD = Math.PI / 180;
const clamp01 = (v: number) => Math.min(1, Math.max(0, v));
const smooth = (edge0: number, edge1: number, value: number) => {
    const t = clamp01((value - edge0) / (edge1 - edge0));
    return t * t * (3 - 2 * t);
};

function segmentDistance(px: number, py: number, ax: number, ay: number, bx: number, by: number): number {
    const abx = bx - ax;
    const aby = by - ay;
    const lengthSq = abx * abx + aby * aby || 1;
    const t = clamp01(((px - ax) * abx + (py - ay) * aby) / lengthSq);
    return Math.hypot(px - (ax + abx * t), py - (ay + aby * t));
}

function softSpot(px: number, py: number, ax: number, ay: number, bx: number, by: number, radius: number): number {
    return Math.pow(clamp01(1 - segmentDistance(px, py, ax, ay, bx, by) / radius), 1.6);
}

function createWeights(): Float32Array {
    const weights = new Float32Array(VERTEX_COUNT * BONE_COUNT);
    const set = (vertex: number, bone: BoneName, value: number) => {
        weights[vertex * BONE_COUNT + BONE_INDEX[bone]] += value;
    };
    for (let row = 0; row <= ROWS; row++) {
        const y = (H * row) / ROWS;
        for (let col = 0; col <= COLS; col++) {
            const x = (W * col) / COLS;
            const vertex = row * (COLS + 1) + col;

            // Head/upper hair turn around the neck; the weight fades into the
            // collar so there is no seam (single texture + LBS).
            const headWeight = smooth(355, 300, y);
            set(vertex, "head", headWeight);

            // Near (viewer-left) sleeve and hand.
            if (x > 145 && x < 240 && y > 380 && y < 480) {
                const sideMask = smooth(238, 215, x);
                set(vertex, "armLU", softSpot(x, y, 212, 392, 185, 426, 34) * sideMask);
                set(vertex, "armLD", softSpot(x, y, 185, 426, 160, 452, 30) * sideMask);
            }
            // Far (viewer-right) sleeve and hand.
            if (x > 298 && x < 395 && y > 378 && y < 452) {
                const sideMask = smooth(300, 318, x);
                set(vertex, "armRU", softSpot(x, y, 318, 393, 342, 409, 30) * sideMask);
                set(vertex, "armRD", softSpot(x, y, 342, 409, 360, 427, 28) * sideMask);
            }

            // Legs below the skirt: split left/right around the centre and
            // distribute hip/knee/ankle weights vertically. Weights fade in
            // from y=544 so the skirt and legs stay one continuous mesh.
            const below = smooth(544, 565, y);
            if (below > 0) {
                // The two shoe silhouettes meet around x=255 in the source
                // art; keep each whole shoe on its own leg so the foot never
                // shears across the center line.
                const leftShare = smooth(262, 248, x);
                const rightShare = 1 - leftShare;
                // The whole shoe/sock is a rigid foot piece. Previously only
                // the bottom 15px belonged to the foot bone, which tore the
                // shoe and made the toe curl upward.
                const footWeight = smooth(562, 580, y);
                const shinWeight = smooth(552, 568, y) * (1 - footWeight);
                const thighWeight = Math.max(0, 1 - shinWeight - footWeight);
                set(vertex, "legLU", below * leftShare * thighWeight);
                set(vertex, "legLD", below * leftShare * shinWeight);
                set(vertex, "legLF", below * leftShare * footWeight);
                set(vertex, "legRU", below * rightShare * thighWeight);
                set(vertex, "legRD", below * rightShare * shinWeight);
                set(vertex, "legRF", below * rightShare * footWeight);
            }

            // Tail/hair sweep on the lower left follows a soft tail bone.
            if (x < 175 && y > 405 && y < 525) {
                const tailWeight = smooth(175, 145, x) * smooth(405, 435, y) * smooth(525, 500, y) * 0.65;
                set(vertex, "tail", tailWeight);
            }

            let nonRoot = 0;
            for (let b = 1; b < BONE_COUNT; b++)
                nonRoot += weights[vertex * BONE_COUNT + b];
            const scale = nonRoot > 1 ? 1 / nonRoot : 1;
            let total = 0;
            for (let b = 1; b < BONE_COUNT; b++) {
                const v = weights[vertex * BONE_COUNT + b] * scale;
                weights[vertex * BONE_COUNT + b] = v;
                total += v;
            }
            weights[vertex * BONE_COUNT] = Math.max(0, 1 - total);
        }
    }
    return weights;
}

type Mat = [number, number, number, number, number, number];
const matIdentity = (): Mat => [1, 0, 0, 0, 1, 0];
const matTranslate = (dx: number, dy: number): Mat => [1, 0, dx, 0, 1, dy];
const matRotate = (pivot: Vec2, degrees: number): Mat => {
    const a = degrees * RAD;
    const c = Math.cos(a);
    const s = Math.sin(a);
    return [c, -s, pivot[0] - c * pivot[0] + s * pivot[1], s, c, pivot[1] - s * pivot[0] - c * pivot[1]];
};
const matMul = (a: Mat, b: Mat): Mat => [
    a[0] * b[0] + a[1] * b[3], a[0] * b[1] + a[1] * b[4], a[0] * b[2] + a[1] * b[5] + a[2],
    a[3] * b[0] + a[4] * b[3], a[3] * b[1] + a[4] * b[4], a[3] * b[2] + a[4] * b[5] + a[5],
];

type LocalPose = {
    rootDx: number;
    rootDy: number;
    rootRot: number;
    headRot: number;
    armLU: number;
    armLD: number;
    armRU: number;
    armRD: number;
    legLU: number;
    legLD: number;
    legLF: number;
    legRU: number;
    legRD: number;
    legRF: number;
    tail: number;
};

const ZERO_POSE: LocalPose = {
    rootDx: 0, rootDy: 0, rootRot: 0, headRot: 0,
    armLU: 0, armLD: 0, armRU: 0, armRD: 0,
    legLU: 0, legLD: 0, legLF: 0, legRU: 0, legRD: 0, legRF: 0, tail: 0,
};

function walkPose(phase: number, motion: number): LocalPose {
    const p = phase;
    const s = Math.sin(p);
    const rightSwing = Math.max(0, Math.cos(p));
    const leftSwing = Math.max(0, -Math.cos(p));
    const thigh = 18 * motion;
    const knee = 28 * motion;
    const legLU = thigh * s;
    const legRU = -thigh * s;
    const legLD = knee * leftSwing;
    const legRD = knee * rightSwing;
    const rootRot = (1.6 + 0.15 * Math.sin(2 * p)) * motion;
    return {
        ...ZERO_POSE,
        rootDy: -3.0 * Math.abs(Math.cos(p)) * motion,
        rootRot,
        headRot: (-0.9 - 0.6 * Math.sin(p + 0.5)) * motion,
        // Arms swing opposite the legs, with slightly delayed elbows.
        armLU: -8 * s * motion,
        armRU: 8 * s * motion,
        armLD: (5 + 3 * Math.sin(p - 0.3)) * motion,
        armRD: (5 - 3 * Math.sin(p - 0.3)) * motion,
        legLU,
        legLD,
        legRU,
        legRD,
        // Keep the soles level relative to the ground: the ankle cancels the
        // thigh+shin rotation completely, so toes do not curl upward.
        legLF: -(rootRot + legLU + legLD),
        legRF: -(rootRot + legRU + legRD),
        tail: 4.5 * Math.sin(p + 0.8) * motion,
    };
}

function actionPose(mode: Exclude<MeshRigMode, "walk">, clock: number, motion: number): LocalPose {
    const wave = (hz: number) => Math.sin(clock * Math.PI * 2 * hz);
    if (mode === "idle") {
        const breath = wave(0.33);
        return {
            ...ZERO_POSE,
            rootDy: -1.4 * breath * motion,
            headRot: 0.8 * wave(0.18) * motion,
            armLU: 1.2 * breath * motion,
            armRU: -1.2 * breath * motion,
            armLD: 3 * motion,
            armRD: 3 * motion,
            tail: 3 * wave(0.25) * motion,
        };
    }
    if (mode === "look") {
        const s = wave(0.45);
        return {
            ...ZERO_POSE,
            rootRot: 0.6 * s * motion,
            headRot: 9 * s * motion,
            armLU: 2 * s * motion, armRU: 2 * s * motion,
            armLD: 3 * motion, armRD: 3 * motion,
            legLU: 1.2 * s * motion, legRU: 1.2 * s * motion,
            tail: 4 * s * motion,
        };
    }
    if (mode === "wave") {
        const s = wave(2.2);
        return {
            ...ZERO_POSE,
            rootDy: -1.0 * Math.abs(wave(2.0)) * motion,
            rootRot: 0.8 * motion,
            headRot: -1.2 + 0.4 * s * motion,
            armRU: (-52 - 5 * s) * motion,
            armRD: (-18 + 16 * s) * motion,
            armLU: 4 * motion, armLD: 4 * motion,
            legLU: 1.5 * wave(1.0) * motion, legRU: -1.5 * wave(1.0) * motion,
            tail: 4 * wave(1.1) * motion,
        };
    }
    if (mode === "cheer") {
        const bounce = Math.abs(wave(1.7));
        const s = wave(1.7);
        return {
            ...ZERO_POSE,
            rootDy: -4.5 * bounce * motion,
            rootRot: 0.5 * motion,
            headRot: (-1.5 + 0.6 * s) * motion,
            armLU: (52 + 4 * s) * motion, armRU: (-52 - 4 * s) * motion,
            armLD: (6 + 4 * s) * motion, armRD: (6 - 4 * s) * motion,
            legLU: 5 * s * motion, legRU: -5 * s * motion,
            legLD: 10 * bounce * motion, legRD: 10 * bounce * motion,
            legLF: -5 * s * motion, legRF: 5 * s * motion,
            tail: 6 * s * motion,
        };
    }
    if (mode === "stretch") {
        const s = 0.5 - 0.5 * Math.cos(clock * Math.PI * 2 * 0.5);
        return {
            ...ZERO_POSE,
            rootDy: -4 * s * motion,
            rootRot: -2.2 * s * motion,
            headRot: -2.5 * s * motion,
            armLU: 60 * s * motion, armRU: -60 * s * motion,
            armLD: -4 * s * motion, armRD: -4 * s * motion,
            legLU: -2 * s * motion, legRU: 2 * s * motion,
            tail: 4 * s * motion,
        };
    }
    if (mode === "step" || mode === "pacing") {
        const p = clock * Math.PI * 2 * (mode === "step" ? 1.6 : 1.3);
        const s = Math.sin(p);
        const leftLift = Math.max(0, -Math.cos(p));
        const rightLift = Math.max(0, Math.cos(p));
        const legLU = -14 * s * motion;
        const legRU = 14 * s * motion;
        const legLD = 28 * leftLift * motion;
        const legRD = 28 * rightLift * motion;
        return {
            ...ZERO_POSE,
            rootDy: -2.2 * Math.abs(Math.cos(p)) * motion,
            rootRot: 0.8 * motion,
            headRot: (mode === "pacing" ? 7 * Math.sin(clock * Math.PI * 2 * 0.4) : -0.4 - 0.4 * Math.sin(p + 0.5)) * motion,
            armLU: -6 * s * motion, armRU: 6 * s * motion,
            armLD: 5 * motion, armRD: 5 * motion,
            legLU, legRU, legLD, legRD,
            legLF: -(legLU + legLD),
            legRF: -(legRU + legRD),
            tail: 4 * s * motion,
        };
    }
    if (mode === "dance") {
        const p = clock * Math.PI * 2 * 1.4;
        const s = Math.sin(p);
        const s2 = Math.sin(p * 2);
        const legLU = 8 * s * motion;
        const legRU = -8 * s * motion;
        const legLD = 12 * Math.max(0, s) * motion;
        const legRD = 12 * Math.max(0, -s) * motion;
        return {
            ...ZERO_POSE,
            rootDx: 4 * s * motion, rootDy: -2 * Math.abs(s) * motion,
            rootRot: 4 * s * motion,
            headRot: (-2 * s + 1.5 * s2) * motion,
            armLU: (15 * s + 8) * motion, armRU: (15 * s - 8) * motion,
            armLD: (8 + 5 * s) * motion, armRD: (8 - 5 * s) * motion,
            legLU, legRU, legLD, legRD,
            legLF: -(legLU + legLD),
            legRF: -(legRU + legRD),
            tail: 10 * s * motion,
        };
    }
    if (mode === "crouch") {
        const s = (0.5 - 0.5 * Math.cos(clock * Math.PI * 2 * 0.8)) * motion;
        const legLU = 12 * s;
        const legRU = -12 * s;
        const legLD = 28 * s;
        const legRD = 28 * s;
        return {
            ...ZERO_POSE,
            rootDy: 6 * s,
            rootRot: -0.5 * s,
            headRot: 1.5 * s,
            armLU: 15 * s, armRU: -15 * s, armLD: 6 * s, armRD: 6 * s,
            legLU, legRU, legLD, legRD,
            legLF: -(legLU + legLD),
            legRF: -(legRU + legRD),
            tail: 4 * s,
        };
    }
    if (mode === "poked") {
        const decay = Math.exp(-clock * 2);
        const s = Math.sin(clock * Math.PI * 2 * 4) * decay * motion;
        return {
            ...ZERO_POSE,
            rootDy: 2.2 * s, rootRot: 1.2 * s, headRot: 1.5 * s,
            armLU: 8 * motion, armRU: -8 * motion, armLD: 5 * motion, armRD: 5 * motion,
            legLU: 4 * motion, legRU: -4 * motion, legLD: 6 * motion, legRD: 6 * motion,
            tail: 4 * s,
        };
    }
    // dragging: held up, limbs dangle with a loose sway
    const s = Math.sin(clock * Math.PI * 2 * 1.2);
    const s2 = Math.sin(clock * Math.PI * 2 * 2.4);
    return {
        ...ZERO_POSE,
        rootDy: 1.5 * s * motion, rootRot: 5 * s2 * motion,
        headRot: (-2 + 2 * s) * motion,
        armLU: (55 + 15 * s2) * motion, armRU: (-55 - 15 * s2) * motion,
        armLD: 15 * s2 * motion, armRD: -15 * s2 * motion,
        legLU: (-10 + 8 * s2) * motion, legRU: (10 - 8 * s2) * motion,
        legLD: 10 * s2 * motion, legRD: -10 * s2 * motion,
        tail: 6 * s * motion,
    };
}

function compileShader(gl: WebGLRenderingContext, type: number, source: string): WebGLShader {
    const shader = gl.createShader(type);
    if (!shader)
        throw new Error("shader allocation failed");
    gl.shaderSource(shader, source);
    gl.compileShader(shader);
    if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
        const log = gl.getShaderInfoLog(shader);
        gl.deleteShader(shader);
        throw new Error(`shader compile failed: ${log}`);
    }
    return shader;
}

function createProgram(gl: WebGLRenderingContext): WebGLProgram {
    const vs = compileShader(gl, gl.VERTEX_SHADER, `
        attribute vec2 a_pos;
        attribute vec2 a_uv;
        varying vec2 v_uv;
        void main() {
            gl_Position = vec4(a_pos, 0.0, 1.0);
            v_uv = a_uv;
        }
    `);
    const fs = compileShader(gl, gl.FRAGMENT_SHADER, `
        precision mediump float;
        uniform sampler2D u_tex;
        varying vec2 v_uv;
        void main() {
            vec4 c = texture2D(u_tex, v_uv);
            gl_FragColor = vec4(c.rgb * c.a, c.a);
        }
    `);
    const program = gl.createProgram();
    if (!program)
        throw new Error("program allocation failed");
    gl.attachShader(program, vs);
    gl.attachShader(program, fs);
    gl.linkProgram(program);
    gl.deleteShader(vs);
    gl.deleteShader(fs);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
        const log = gl.getProgramInfoLog(program);
        gl.deleteProgram(program);
        throw new Error(`program link failed: ${log}`);
    }
    return program;
}

/**
 * Polaris 自研大肥鱼网格关节角色（0.2.9 WIP）。
 *
 * 一整张 walkpass 插画被细分为 50×62 三角网格；每个顶点按区域带权重绑定到
 * 根/头/左右上臂/前臂/左右大腿/小腿/脚/尾巴等骨骼。每帧在 CPU 做线性混合
 * 蒙皮（LBS），由 WebGL 贴图绘制。因为是一张连续贴图、连续权重，不再有
 * 剪头/剪脚的接缝；所有关节（肩、肘、髋、膝、踝、颈、尾）都是可转动的骨骼。
 */
export function DafeiyuMeshRig({ mode, facing }: { mode: MeshRigMode; facing: RigFacing }) {
    const canvasRef = useRef<HTMLCanvasElement | null>(null);
    useEffect(() => {
        const canvas = canvasRef.current;
        if (!canvas)
            return;
        const gl = canvas.getContext("webgl", { alpha: true, premultipliedAlpha: true, antialias: true });
        if (!gl)
            return;
        let disposed = false;
        let raf = 0;
        let program: WebGLProgram | null = null;
        let texture: WebGLTexture | null = null;
        let positionBuffer: WebGLBuffer | null = null;
        let uvBuffer: WebGLBuffer | null = null;
        let indexBuffer: WebGLBuffer | null = null;
        let image: HTMLImageElement | null = null;
        let ready = false;
        let last = performance.now();
        let clock = 0;
        let phase = 0;
        const reduceMotion = window.matchMedia?.("(prefers-reduced-motion: reduce)").matches ?? false;

        try {
            program = createProgram(gl);
            const uTex = gl.getUniformLocation(program, "u_tex");
            const aPos = gl.getAttribLocation(program, "a_pos");
            const aUv = gl.getAttribLocation(program, "a_uv");

            const rest = new Float32Array(VERTEX_COUNT * 2);
            const uvs = new Float32Array(VERTEX_COUNT * 2);
            for (let row = 0; row <= ROWS; row++) {
                for (let col = 0; col <= COLS; col++) {
                    const i = row * (COLS + 1) + col;
                    const x = (W * col) / COLS;
                    const y = (H * row) / ROWS;
                    rest[i * 2] = x;
                    rest[i * 2 + 1] = y;
                    uvs[i * 2] = x / W;
                    uvs[i * 2 + 1] = 1 - y / H;
                }
            }
            const indices = new Uint16Array(COLS * ROWS * 6);
            for (let row = 0; row < ROWS; row++) {
                for (let col = 0; col < COLS; col++) {
                    const a = row * (COLS + 1) + col;
                    const b = a + 1;
                    const c = a + COLS + 1;
                    const d = c + 1;
                    const t = (row * COLS + col) * 6;
                    indices[t] = a; indices[t + 1] = b; indices[t + 2] = c;
                    indices[t + 3] = b; indices[t + 4] = d; indices[t + 5] = c;
                }
            }
            const weights = createWeights();
            const positions = new Float32Array(VERTEX_COUNT * 2);
            const matrices: Mat[] = Array.from({ length: BONE_COUNT }, () => matIdentity());
            const localAngles: number[] = new Array(BONE_COUNT).fill(0);

            positionBuffer = gl.createBuffer();
            gl.bindBuffer(gl.ARRAY_BUFFER, positionBuffer);
            gl.bufferData(gl.ARRAY_BUFFER, positions.byteLength, gl.DYNAMIC_DRAW);
            uvBuffer = gl.createBuffer();
            gl.bindBuffer(gl.ARRAY_BUFFER, uvBuffer);
            gl.bufferData(gl.ARRAY_BUFFER, uvs, gl.STATIC_DRAW);
            indexBuffer = gl.createBuffer();
            gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, indexBuffer);
            gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, indices, gl.STATIC_DRAW);

            gl.useProgram(program);
            gl.uniform1i(uTex, 0);
            gl.disable(gl.DEPTH_TEST);
            gl.disable(gl.CULL_FACE);
            gl.enable(gl.BLEND);
            gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
            gl.viewport(0, 0, W, H);
            gl.clearColor(0, 0, 0, 0);

            image = new Image();
            image.onload = () => {
                if (disposed || !gl || !image)
                    return;
                texture = gl.createTexture();
                gl.activeTexture(gl.TEXTURE0);
                gl.bindTexture(gl.TEXTURE_2D, texture);
                gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, 1 as unknown as boolean);
                gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
                gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
                gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
                gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
                gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, image);
                ready = true;
            };
            image.src = rigAtlas;

            const draw = (now: number) => {
                if (disposed)
                    return;
                const dt = Math.min(0.05, Math.max(0, (now - last) / 1000));
                last = now;
                clock += dt;
                const motion = reduceMotion ? 0.2 : 1;
                let pose: LocalPose;
                if (mode === "walk") {
                    phase += dt * Math.PI * 2 * 2.1;
                    pose = walkPose(phase, motion);
                }
                else {
                    pose = actionPose(mode, clock, motion);
                }

                localAngles.fill(0);
                localAngles[0] = pose.rootRot;
                localAngles[1] = pose.headRot;
                localAngles[2] = pose.armLU; localAngles[3] = pose.armLD;
                localAngles[4] = pose.armRU; localAngles[5] = pose.armRD;
                localAngles[6] = pose.legLU; localAngles[7] = pose.legLD; localAngles[8] = pose.legLF;
                localAngles[9] = pose.legRU; localAngles[10] = pose.legRD; localAngles[11] = pose.legRF;
                localAngles[12] = pose.tail;
                matrices[0] = matMul(matTranslate(pose.rootDx, pose.rootDy), matRotate(PIVOTS.root, localAngles[0]));
                for (let b = 1; b < BONE_COUNT; b++)
                    matrices[b] = matMul(matrices[PARENT[b]], matRotate(PIVOTS[BONES[b]], localAngles[b]));

                for (let v = 0; v < VERTEX_COUNT; v++) {
                    const x = rest[v * 2];
                    const y = rest[v * 2 + 1];
                    let sx = 0;
                    let sy = 0;
                    for (let b = 0; b < BONE_COUNT; b++) {
                        const w = weights[v * BONE_COUNT + b];
                        if (w === 0)
                            continue;
                        const m = matrices[b];
                        sx += w * (m[0] * x + m[1] * y + m[2]);
                        sy += w * (m[3] * x + m[4] * y + m[5]);
                    }
                    positions[v * 2] = (sx / W) * 2 - 1;
                    positions[v * 2 + 1] = 1 - (sy / H) * 2;
                }

                gl.clear(gl.COLOR_BUFFER_BIT);
                if (ready && texture) {
                    gl.useProgram(program);
                    gl.activeTexture(gl.TEXTURE0);
                    gl.bindTexture(gl.TEXTURE_2D, texture);
                    gl.bindBuffer(gl.ARRAY_BUFFER, positionBuffer);
                    gl.bufferSubData(gl.ARRAY_BUFFER, 0, positions);
                    gl.enableVertexAttribArray(aPos);
                    gl.vertexAttribPointer(aPos, 2, gl.FLOAT, false, 0, 0);
                    gl.bindBuffer(gl.ARRAY_BUFFER, uvBuffer);
                    gl.enableVertexAttribArray(aUv);
                    gl.vertexAttribPointer(aUv, 2, gl.FLOAT, false, 0, 0);
                    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, indexBuffer);
                    gl.drawElements(gl.TRIANGLES, indices.length, gl.UNSIGNED_SHORT, 0);
                }
                raf = requestAnimationFrame(draw);
            };
            raf = requestAnimationFrame(draw);
        }
        catch (error) {
            console.warn("自研大肥鱼网格角色初始化失败：", error);
        }

        return () => {
            disposed = true;
            cancelAnimationFrame(raf);
            if (image)
                image.onload = null;
            if (gl) {
                if (program) gl.deleteProgram(program);
                if (texture) gl.deleteTexture(texture);
                if (positionBuffer) gl.deleteBuffer(positionBuffer);
                if (uvBuffer) gl.deleteBuffer(uvBuffer);
                if (indexBuffer) gl.deleteBuffer(indexBuffer);
            }
        };
    }, [mode]);

    return (
        <div className="pet-art pet-art-dafeiyu pet-rig-outer" aria-hidden="true">
            <div className={`pet-rig pet-rig-mesh${facing === "left" ? " pet-rig-flipped" : ""}`} data-rig={mode} data-rig-engine="mesh">
                <canvas ref={canvasRef} className="pet-rig-canvas" width={W} height={H} />
            </div>
        </div>
    );
}
