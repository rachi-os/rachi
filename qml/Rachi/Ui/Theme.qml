pragma Singleton
import QtQuick

// Interface only: the host fills it from Theme.json (05.6). No default values on purpose.
// Groups are inline components so that qmllint sees every key (`Theme.color.bg.base` is typed).
// Generated from the schema of crates/rachi-theme (see its README); do not edit by hand.
QtObject {
    component ColorBgTokens: QtObject {
        property color base
        property color sunken
        property color raised
        property color overlay
        property color scrim
    }
    component ColorFgTokens: QtObject {
        property color primary
        property color secondary
        property color muted
        property color onAccent
        property color disabled
    }
    component ColorBorderTokens: QtObject {
        property color subtle
        property color strong
        property color focus
    }
    component ColorAccentTokens: QtObject {
        property color fg
        property color bg
        property color hover
        property color press
    }
    component ColorStateTokens: QtObject {
        property color hover
        property color press
        property color selected
        property color focusRing
    }
    component ColorIslandTokens: QtObject {
        property color bg
        property color primary
        property color secondary
        property color muted
        property color accent
        property color danger
        property color selected
        property color selectedText
        property color raised
        property color hover
        property color line
        property color lineStrong
        property color focus
    }
    component ColorStatusSuccessTokens: QtObject {
        property color fg
        property color bg
        property color border
    }
    component ColorStatusWarningTokens: QtObject {
        property color fg
        property color bg
        property color border
    }
    component ColorStatusDangerTokens: QtObject {
        property color fg
        property color bg
        property color border
    }
    component ColorStatusInfoTokens: QtObject {
        property color fg
        property color bg
        property color border
    }
    component ColorStatusTokens: QtObject {
        property ColorStatusSuccessTokens success: ColorStatusSuccessTokens {}
        property ColorStatusWarningTokens warning: ColorStatusWarningTokens {}
        property ColorStatusDangerTokens danger: ColorStatusDangerTokens {}
        property ColorStatusInfoTokens info: ColorStatusInfoTokens {}
    }
    component ColorTokens: QtObject {
        property ColorBgTokens bg: ColorBgTokens {}
        property ColorFgTokens fg: ColorFgTokens {}
        property ColorBorderTokens border: ColorBorderTokens {}
        property ColorAccentTokens accent: ColorAccentTokens {}
        property ColorStateTokens state: ColorStateTokens {}
        property ColorIslandTokens island: ColorIslandTokens {}
        property ColorStatusTokens status: ColorStatusTokens {}
    }
    component SpaceTokens: QtObject {
        property real xxs
        property real xs
        property real s
        property real m
        property real l
        property real xl
    }
    component RadiusTokens: QtObject {
        property real xs
        property real s
        property real m
        property real l
        property real full
    }
    component TypeFamilyTokens: QtObject {
        property string sans
        property string mono
    }
    component TypeSizeTokens: QtObject {
        property real caption
        property real bodyS
        property real body
        property real bodyL
        property real titleS
        property real title
        property real display
    }
    component TypeWeightTokens: QtObject {
        property int regular
        property int medium
        property int semibold
    }
    component TypeLineHeightTokens: QtObject {
        property real tight
        property real normal
        property real relaxed
    }
    component TypeTokens: QtObject {
        property TypeFamilyTokens family: TypeFamilyTokens {}
        property TypeSizeTokens size: TypeSizeTokens {}
        property TypeWeightTokens weight: TypeWeightTokens {}
        property TypeLineHeightTokens lineHeight: TypeLineHeightTokens {}
    }
    component MotionDurationTokens: QtObject {
        property int instant
        property int fast
        property int normal
        property int slow
        property int island
        property int wave
    }
    component MotionDelayTokens: QtObject {
        property int show
        property int hide
        property int grace
        property int hold
    }
    component MotionEasingTokens: QtObject {
        property var standard
        property var decelerate
        property var accelerate
        property var linear
        property var island
    }
    component MotionSpringTokens: QtObject {
        property var snappy
    }
    component MotionTokens: QtObject {
        property MotionDurationTokens duration: MotionDurationTokens {}
        property MotionDelayTokens delay: MotionDelayTokens {}
        property MotionEasingTokens easing: MotionEasingTokens {}
        property MotionSpringTokens spring: MotionSpringTokens {}
    }
    component EffectsBlurTokens: QtObject {
        property real panel
        property real overlay
    }
    component EffectsOpacityTokens: QtObject {
        property real bar
        property real island
    }
    component EffectsTokens: QtObject {
        property var elevation
        property EffectsBlurTokens blur: EffectsBlurTokens {}
        property EffectsOpacityTokens opacity: EffectsOpacityTokens {}
    }
    component ComponentBarPanelHeightTokens: QtObject {
        property real s
        property real m
        property real l
    }
    component ComponentBarPanelTextSizeTokens: QtObject {
        property real s
        property real m
        property real l
    }
    component ComponentBarPanelBorderTokens: QtObject {
        property real width
    }
    component ComponentBarPanelTokens: QtObject {
        property ComponentBarPanelHeightTokens height: ComponentBarPanelHeightTokens {}
        property ComponentBarPanelTextSizeTokens textSize: ComponentBarPanelTextSizeTokens {}
        property real padding
        property real paddingTight
        property real gap
        property real islandGap
        property real zoneGap
        property real radius
        property real floatingInset
        property ComponentBarPanelBorderTokens border: ComponentBarPanelBorderTokens {}
    }
    component ComponentIslandTokens: QtObject {
        property real openWidthCenter
        property real openWidthSide
        property real openRadius
        property real buttonSize
        property real buttonGap
        property real buttonPitch
        property real tileHeight
        property real tileGap
        property real tileRadius
        property real padding
        property real paddingEnd
        property real closeSize
        property real columns
        property real fadeStart
    }
    component ComponentIconSizeTokens: QtObject {
        property real s
        property real m
        property real l
    }
    component ComponentIconTokens: QtObject {
        property ComponentIconSizeTokens size: ComponentIconSizeTokens {}
    }
    component ComponentTokens: QtObject {
        property ComponentBarPanelTokens barPanel: ComponentBarPanelTokens {}
        property ComponentIslandTokens island: ComponentIslandTokens {}
        property ComponentIconTokens icon: ComponentIconTokens {}
    }
    component UiTokens: QtObject {
        property string scheme
        property string effects
        property string motion
    }

    property ColorTokens color: ColorTokens {}
    property SpaceTokens space: SpaceTokens {}
    property RadiusTokens radius: RadiusTokens {}
    property TypeTokens type: TypeTokens {}
    property MotionTokens motion: MotionTokens {}
    property EffectsTokens effects: EffectsTokens {}
    property ComponentTokens component: ComponentTokens {}
    property UiTokens ui: UiTokens {}
}
