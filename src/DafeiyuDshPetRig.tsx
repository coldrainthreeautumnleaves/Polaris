import { useEffect, useRef } from "react";

export type DshPetRigMode = "idle" | "walk" | "look" | "wave" | "cheer" | "stretch" | "dance" | "crouch" | "talk" | "poked" | "dragging" | "error";
type Facing = "front" | "left" | "right";

/**
 * 使用成熟开源项目 PC2005-cloud/dsh-pet 的透明动画素材（MIT 代码许可；
 * 动画/素材允许开源使用，角色原型按 CC BY-NC-SA 4.0）。
 *
 * 素材原样复制自 https://github.com/PC2005-cloud/dsh-pet 的
 * dsh-pet/assets/webm/，没有改画；上游 LICENSE 与 README 存于
 * public/dsh-pet/。本组件只做 Polaris 的播放适配：按对话/动作模式选择
 * 对应的成熟 WebM（VP9-Alpha），在 PetApp 的小窗口里循环播放；朝左时
 * 整段水平镜像。来源与二创权利见 THIRD_PARTY_NOTICES.md。
 */
export const DSH_PET_CLIP_BY_MODE: Record<DshPetRigMode, string> = {
    idle: "待机呼吸休闲",
    walk: "开心小跑",
    wave: "点击回应-元气挥手",
    look: "工作状态-思考冒泡",
    talk: "碎碎念-对屏碎碎念",
    cheer: "工作状态-雀跃庆祝",
    error: "工作状态-垂头叹气冒汗",
    dragging: "被鼠标拖拽悬空反馈",
    poked: "点击回应-开心跃动",
    stretch: "优雅女仆舞",
    dance: "优雅女仆舞",
    crouch: "睡觉-循环",
};

const UNIQUE_CLIPS = Array.from(new Set(Object.values(DSH_PET_CLIP_BY_MODE)));
const clipUrl = (clip: string) => encodeURI(`/dsh-pet/webm/${clip}.webm`);

export function DafeiyuDshPetRig({ mode, facing }: { mode: DshPetRigMode; facing: Facing }) {
    const activeClip = DSH_PET_CLIP_BY_MODE[mode];
    const videoRefs = useRef<Record<string, HTMLVideoElement | null>>({});

    useEffect(() => {
        for (const clip of UNIQUE_CLIPS) {
            const video = videoRefs.current[clip];
            if (!video)
                continue;
            if (clip === activeClip) {
                try {
                    video.currentTime = 0;
                }
                catch { /* 元数据尚未就绪时忽略，加载后会自动从头播放 */ }
                void video.play().catch(() => { /* 隐藏/不可自动播放时忽略；下一个手势或模式切换会重试 */ });
            }
            else if (!video.paused) {
                video.pause();
            }
        }
    }, [activeClip]);

    return (
        <div className="pet-art pet-art-dafeiyu pet-rig-outer" aria-hidden="true">
            <div className="pet-rig pet-dshpet-rig" data-rig={mode} data-rig-engine="dsh-pet" data-clip-id={mode} data-clip-name={activeClip} data-mirrored={facing === "left" ? "true" : "false"}>
                {UNIQUE_CLIPS.map((clip) => (
                    <video
                        key={clip}
                        ref={(element) => { videoRefs.current[clip] = element; }}
                        className={"pet-dshpet-video" + (facing === "left" ? " flipped" : "")}
                        data-active={clip === activeClip ? "true" : "false"}
                        src={clipUrl(clip)}
                        muted
                        loop
                        playsInline
                        preload="auto"
                        autoPlay={clip === activeClip}
                    />
                ))}
            </div>
        </div>
    );
}
