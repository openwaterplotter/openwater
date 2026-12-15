// The chart status banner (FR-CUR-003, FR-CUR-004), across the top while there's something to
// do: no charts yet, updates, not checked lately, or withdrawn charts. One action and Later;
// red when it matters for navigation. Getting charts after the first time is rare, so the app
// reminds rather than giving it a place of its own.
import QtQuick

Rectangle {
    id: banner
    // Main.qml: the charts' state (chartsState) and what each action opens.
    required property var app

    height: Math.max(64, bannerRow.implicitHeight + 20)
    radius: 12
    readonly property bool red: banner.app.chartsState.indicator === "red"
    color: red ? Theme.c("#fdecea") : Theme.c("#fff6dd")
    border.color: red ? Theme.c("#d92d20") : Theme.c("#e0a100")
    border.width: 2

    Row {
        id: bannerRow
        anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter; margins: 14 }
        spacing: 12
        Rectangle {
            anchors.verticalCenter: parent.verticalCenter
            width: 16; height: 16; radius: 8
            color: banner.app.chartsItem.indicatorColour(banner.app.chartsState.indicator)
        }
        Text {
            anchors.verticalCenter: parent.verticalCenter
            width: bannerRow.width - 16 - bannerButton.width - laterText.width - 3 * bannerRow.spacing
            wrapMode: Text.WordWrap
            font.pixelSize: 16
            color: Theme.c("#1b1f24")
            text: {
                const a = banner.app.chartsState.action
                if (a === "get") return "No charts on this device yet."
                if (a === "review") return banner.app.chartsState.indicator_text + ". Don't rely on them."
                // After Update all failed (so the banner doesn't come back with no
                // word of why), the reason.
                const failed = !banner.app.chartsState.job && banner.app.chartsState.last_error
                    ? " " + banner.app.chartsState.last_error : ""
                return "Charts: " + banner.app.chartsState.indicator_text + "." + failed
            }
        }
        Rectangle {
            id: bannerButton
            anchors.verticalCenter: parent.verticalCenter
            width: bannerButtonText.implicitWidth + 28
            height: 44
            radius: 8
            color: Theme.keep("#ea580c")
            Text {
                id: bannerButtonText
                anchors.centerIn: parent
                font.pixelSize: 16
                font.bold: true
                color: Theme.keep("white")
                text: {
                    const a = banner.app.chartsState.action
                    return a === "get" ? "Get charts" : a === "update" ? "Update all"
                         : a === "check" ? "Check now" : "Show me"
                }
            }
            TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: banner.app.bannerAction() }
        }
        Text {
            id: laterText
            anchors.verticalCenter: parent.verticalCenter
            text: "Later"
            font.pixelSize: 16
            color: Theme.c("#5b6670")
            padding: 8
            TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: banner.app.bannerDismissed = banner.app.bannerKey }
        }
    }
}
