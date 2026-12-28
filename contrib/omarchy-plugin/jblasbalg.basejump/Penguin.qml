import QtQuick
import qs.Commons

// The Linux penguin that stands in for Basejump in the bar.
//
// Drawn rather than set as a glyph so the flippers can move: held out to the
// sides while the microphone is open, tucked away when it is not. Everything
// is sized off `u`, so it sits on the bar at the icon size.
Item {
  id: root

  property color body: "white"
  // The bar's own background: the eyes are cut out of the silhouette with it,
  // so the mark reads as one shape on any theme.
  property color cutout: "black"
  property color beak: "#f59e0b"
  property bool wingsOut: false

  readonly property real u: Math.min(width / 14, height / 17)

  implicitWidth: Style.space(14)
  implicitHeight: Style.space(17)

  // Flippers. Held out they clear the body's edge; tucked they slide under it
  // and fade, so the resting mark is one clean silhouette.
  Item {
    id: flippers
    anchors.fill: parent

    Rectangle {
      width: 2.7 * root.u
      height: 7.2 * root.u
      radius: width / 2
      color: root.body
      x: root.wingsOut ? 0.1 * root.u : 4.6 * root.u
      y: root.wingsOut ? 5.6 * root.u : 6.4 * root.u
      opacity: root.wingsOut ? 1 : 0
      transformOrigin: Item.Top
      rotation: root.wingsOut ? -24 : 4

      Behavior on opacity {
        NumberAnimation { duration: Style.duration(180); easing.type: Easing.OutCubic }
      }
      Behavior on rotation {
        NumberAnimation { duration: Style.duration(180); easing.type: Easing.OutCubic }
      }
      Behavior on x {
        NumberAnimation { duration: Style.duration(180); easing.type: Easing.OutCubic }
      }
      Behavior on y {
        NumberAnimation { duration: Style.duration(180); easing.type: Easing.OutCubic }
      }
    }

    Rectangle {
      width: 2.7 * root.u
      height: 7.2 * root.u
      radius: width / 2
      color: root.body
      x: root.wingsOut ? 11.2 * root.u : 6.7 * root.u
      y: root.wingsOut ? 5.6 * root.u : 6.4 * root.u
      opacity: root.wingsOut ? 1 : 0
      transformOrigin: Item.Top
      rotation: root.wingsOut ? 24 : -4

      Behavior on opacity {
        NumberAnimation { duration: Style.duration(180); easing.type: Easing.OutCubic }
      }
      Behavior on rotation {
        NumberAnimation { duration: Style.duration(180); easing.type: Easing.OutCubic }
      }
      Behavior on x {
        NumberAnimation { duration: Style.duration(180); easing.type: Easing.OutCubic }
      }
      Behavior on y {
        NumberAnimation { duration: Style.duration(180); easing.type: Easing.OutCubic }
      }
    }
  }

  // Body: one rounded silhouette.
  Rectangle {
    id: torso
    anchors.horizontalCenter: parent.horizontalCenter
    y: 0.4 * root.u
    width: 9.6 * root.u
    height: 15.8 * root.u
    radius: width / 2
    color: root.body
  }

  // Eyes, cut out of the silhouette.
  Rectangle {
    x: torso.x + 2.4 * root.u
    y: torso.y + 3.6 * root.u
    width: 1.7 * root.u
    height: 1.7 * root.u
    radius: width / 2
    color: root.cutout
  }
  Rectangle {
    x: torso.x + 5.5 * root.u
    y: torso.y + 3.6 * root.u
    width: 1.7 * root.u
    height: 1.7 * root.u
    radius: width / 2
    color: root.cutout
  }

  // Beak: a diamond on its point, between and below the eyes.
  Rectangle {
    anchors.horizontalCenter: parent.horizontalCenter
    y: torso.y + 5.6 * root.u
    width: 2.2 * root.u
    height: 2.2 * root.u
    rotation: 45
    color: root.beak
  }
}
