pragma Singleton
import QtQuick

// Interface only: the host fills it from Theme.json (05.6). No default values on purpose.
// Groups are inline components so that qmllint sees every key (`Theme.color.bg.base` is typed).
QtObject {
    component Background: QtObject {
        property color base
        property color raised
    }
    component Foreground: QtObject {
        property color primary
    }
    component Border: QtObject {
        property color focus
    }
    component ColorGroup: QtObject {
        property Background bg: Background {}
        property Foreground fg: Foreground {}
        property Border border: Border {}
    }
    component SpaceGroup: QtObject {
        property real xs
        property real m
        property real xl
    }
    component RadiusGroup: QtObject {
        property real s
        property real m
    }
    component FamilyGroup: QtObject {
        property string sans
    }
    component SizeGroup: QtObject {
        property real body
    }
    component WeightGroup: QtObject {
        property int medium
    }
    component TypeGroup: QtObject {
        property FamilyGroup family: FamilyGroup {}
        property SizeGroup size: SizeGroup {}
        property WeightGroup weight: WeightGroup {}
    }
    component DurationGroup: QtObject {
        property int fast
    }
    component EasingGroup: QtObject {
        property var standard
    }
    component MotionGroup: QtObject {
        property DurationGroup duration: DurationGroup {}
        property EasingGroup easing: EasingGroup {}
    }
    component BlurGroup: QtObject {
        property real panel
    }
    component EffectsGroup: QtObject {
        property BlurGroup blur: BlurGroup {}
    }
    component ButtonTokens: QtObject {
        property real height
    }
    component ComponentGroup: QtObject {
        property ButtonTokens button: ButtonTokens {}
    }
    component UiState: QtObject {
        property string scheme
        property string effects
        property string motion
    }

    property ColorGroup color: ColorGroup {}
    property SpaceGroup space: SpaceGroup {}
    property RadiusGroup radius: RadiusGroup {}
    property TypeGroup type: TypeGroup {}
    property MotionGroup motion: MotionGroup {}
    property EffectsGroup effects: EffectsGroup {}
    property ComponentGroup component: ComponentGroup {}
    property UiState ui: UiState {}
}
