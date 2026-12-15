// What the desktop app shows when the Rust core can't start (the system couldn't give it a
// thread, say). A GUI app on Windows has no console, so without this window the app would just
// not open. Plain QtQuick: Qt Quick Controls isn't on every platform the app runs on.

#include "start_failure.h"

#include <QGuiApplication>
#include <QQmlApplicationEngine>

int showStartFailure(const QString &reason) {
    QQmlApplicationEngine engine;
    engine.setInitialProperties({{QStringLiteral("reason"), reason}});
    engine.loadData(R"(
import QtQuick
import ChartPlotter
Window {
    id: failed
    required property string reason
    visible: true
    width: 560
    height: 320
    title: "OpenWater Chartplotter"
    color: Theme.c("#ffffff")
    Column {
        anchors.fill: parent
        anchors.margins: 24
        spacing: 16
        Text {
            text: "OpenWater couldn't start"
            font.pixelSize: 22
            font.bold: true
            color: Theme.c("#1b2631")
        }
        Text {
            width: parent.width
            wrapMode: Text.Wrap
            font.pixelSize: 15
            color: Theme.c("#1b2631")
            text: "Close it and open it again. If it still won't start, restart the device. If that doesn't help, report it with the reason below."
        }
        TextEdit {
            width: parent.width
            wrapMode: TextEdit.Wrap
            readOnly: true
            selectByMouse: true
            font.pixelSize: 13
            color: Theme.c("#5d6d7e")
            text: failed.reason
        }
    }
    Rectangle {
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        anchors.margins: 24
        width: 120
        height: 44
        radius: 8
        color: Theme.keep("#ea580c")
        Text {
            anchors.centerIn: parent
            text: "Close"
            font.pixelSize: 16
            color: Theme.keep("#ffffff")
        }
        MouseArea {
            anchors.fill: parent
            onClicked: Qt.quit()
        }
    }
}
)");
    if (engine.rootObjects().isEmpty()) return 1;
    QGuiApplication::exec();
    return 1;
}

