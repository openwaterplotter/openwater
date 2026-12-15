// Choosing a picture for the dashboard (an Image tile's, a background): on
// Windows its own Open dialog; on the Pi, the F10R and Linux the app's list of places (this
// device, USB drives and SD cards, as Storage's Import), each picture shown small. The picture
// chosen is kept by the core in its pictures folder (pictures.rs), and `chosen` gives the name
// it's kept under.
import QtQuick

Item {
    id: picker
    required property var app
    readonly property var core: app.core
    signal chosen(string name)

    // Open it.
    function pick() {
        waitingFor = ""
        if (app.fileDialogs && dialogLoader.status === Loader.Ready) dialogLoader.item.open(core.transferFolder())
        else listOpen = true
    }

    // A local path ("C:\Users\..." or "/home/...") as a file URL.
    function fileUrl(path) { return "file:///" + String(path).replace(/\\/g, "/").replace(/^\//, "") }
    // The file asked to be kept, until the core says it is (or a notice says why not).
    property string waitingFor: ""
    function keep(path) {
        waitingFor = path
        core.pictureAdd(path)
    }
    Connections {
        target: picker.core
        function onSavedChanged() {
            const a = picker.core.pictureAdded
            if (picker.waitingFor !== "" && a && a.from === picker.waitingFor) {
                picker.waitingFor = ""
                picker.chosen(a.name)
            }
        }
    }

    Loader {
        id: dialogLoader
        active: picker.app.fileDialogs
        source: "FilePicker.qml"
        onLoaded: item.pictures = true
        Connections {
            target: dialogLoader.item
            function onOpenChosen(file) {
                const s = file.toString()
                // file:///C:/... on Windows, file:///home/... elsewhere.
                const path = decodeURIComponent(s.replace(/^file:\/\/\//, Qt.platform.os === "windows" ? "" : "/"))
                picker.keep(path)
            }
        }
    }

    // ---- The app's own list (no Open dialog on a kiosk) ----
    property bool listOpen: false
    onListOpenChanged: core.placesWatch(listOpen)
    readonly property var places: core.places
    function placeName(p) {
        if (p.kind === "device") return "This device"
        return (p.kind === "sd" ? "SD card" : "USB drive") + (p.label ? " " + p.label : "")
    }
    readonly property var placeOpen: (places.places || []).find(p => p.id === places.open) || null
    readonly property var pictureFiles: (places.files || []).filter(f => /\.(png|jpe?g)$/i.test(f.name))

    anchors.fill: parent
    visible: listOpen
    z: 200
    Rectangle {
        anchors.fill: parent
        color: Theme.keep("#66000000")
        TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: picker.listOpen = false }
        Rectangle {
            anchors.centerIn: parent
            width: Math.min(640, parent.width - 32)
            height: parent.height - 48
            radius: 16
            color: Theme.c("#ffffff")
            TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds }
            Column {
                id: head
                anchors { left: parent.left; right: parent.right; top: parent.top; margins: 20 }
                spacing: 10
                Text { text: "Choose a picture"; font.pixelSize: 22; font.bold: true; color: Theme.c("#1b1f24") }
                Flow {
                    width: parent.width
                    spacing: 8
                    Repeater {
                        model: picker.places.places || []
                        Rectangle {
                            required property var modelData
                            readonly property bool on: picker.places.open === modelData.id
                            width: Math.max(120, placeText.implicitWidth + 28)
                            height: 48
                            radius: 8
                            color: on ? Theme.c("#1e2a33") : Theme.c("#ffffff")
                            border.color: Theme.c("#1e2a33")
                            border.width: 1.5
                            Text {
                                id: placeText
                                anchors.centerIn: parent
                                text: picker.placeName(parent.modelData)
                                font.pixelSize: 16
                                color: parent.on ? Theme.c("white") : Theme.c("#1b1f24")
                            }
                            TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: picker.core.placeOpen(parent.modelData.id) }
                        }
                    }
                }
                Text {
                    visible: !!picker.places.busy
                    font.pixelSize: 16
                    color: Theme.c("#1b1f24")
                    text: "Opening the drive…"
                }
                Text {
                    visible: !!picker.places.error
                    width: parent.width
                    wrapMode: Text.WordWrap
                    font.pixelSize: 16
                    color: Theme.c("#b42318")
                    text: picker.places.error || ""
                }
                Row {
                    visible: !picker.places.busy && !!picker.places.path
                    width: parent.width
                    spacing: 10
                    Rectangle {
                        id: upButton
                        visible: !!picker.places.folder
                        width: 72; height: 44; radius: 8
                        color: "transparent"
                        border.color: Theme.c("#1e2a33")
                        border.width: 1.5
                        Text { anchors.centerIn: parent; text: "Up"; font.pixelSize: 16; color: Theme.c("#1b1f24") }
                        TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: picker.core.placeFolder("..") }
                    }
                    Text {
                        width: parent.width - (upButton.visible ? upButton.width + 10 : 0)
                        anchors.verticalCenter: parent.verticalCenter
                        wrapMode: Text.WrapAnywhere
                        font.pixelSize: 16
                        font.bold: true
                        color: Theme.c("#1b1f24")
                        text: picker.placeOpen ? picker.placeName(picker.placeOpen)
                              + (picker.places.folder ? " / " + picker.places.folder.split("/").join(" / ") : "") : ""
                    }
                }
            }
            Flickable {
                anchors { left: parent.left; right: parent.right; top: head.bottom; bottom: foot.top; margins: 20 }
                contentHeight: items.implicitHeight
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                property string at: picker.places.path || ""
                onAtChanged: contentY = 0
                Column {
                    id: items
                    width: parent.width
                    spacing: 6
                    Repeater {
                        model: picker.places.busy ? [] : (picker.places.folders || [])
                        Rectangle {
                            required property string modelData
                            width: items.width
                            height: 52
                            radius: 8
                            color: Theme.c("#f4f6f8")
                            Text {
                                anchors { left: parent.left; leftMargin: 14; verticalCenter: parent.verticalCenter }
                                font.pixelSize: 16
                                color: Theme.c("#1b1f24")
                                text: parent.modelData + "  ›"
                            }
                            TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: picker.core.placeFolder(parent.modelData) }
                        }
                    }
                    Text {
                        visible: !picker.places.busy && !!picker.places.path && picker.pictureFiles.length === 0
                        width: parent.width
                        wrapMode: Text.WordWrap
                        font.pixelSize: 16
                        color: Theme.c("#5b6670")
                        text: "There are no pictures (PNG or JPEG) in this folder."
                    }
                    // The pictures, each shown small.
                    Flow {
                        width: parent.width
                        spacing: 8
                        Repeater {
                            model: picker.places.busy ? [] : picker.pictureFiles
                            Rectangle {
                                required property var modelData
                                width: 136; height: 128
                                radius: 8
                                color: Theme.c("#f4f6f8")
                                border.color: Theme.c("#c9d0d6")
                                Image {
                                    anchors { left: parent.left; right: parent.right; top: parent.top; margins: 6 }
                                    height: 90
                                    fillMode: Image.PreserveAspectFit
                                    asynchronous: true
                                    sourceSize.width: 248
                                    source: picker.fileUrl(parent.modelData.path)
                                }
                                Text {
                                    anchors { left: parent.left; right: parent.right; bottom: parent.bottom; margins: 6 }
                                    horizontalAlignment: Text.AlignHCenter
                                    elide: Text.ElideMiddle
                                    font.pixelSize: 12
                                    color: Theme.c("#1b1f24")
                                    text: parent.modelData.name
                                }
                                TapHandler {
                                    gesturePolicy: TapHandler.ReleaseWithinBounds
                                    onTapped: { picker.keep(parent.modelData.path); picker.listOpen = false }
                                }
                            }
                        }
                    }
                }
            }
            Rectangle {
                id: foot
                anchors { left: parent.left; bottom: parent.bottom; margins: 20 }
                width: 110; height: 48; radius: 8
                color: "transparent"
                border.color: Theme.c("#1e2a33")
                border.width: 1.5
                Text { anchors.centerIn: parent; text: "Cancel"; font.pixelSize: 17; color: Theme.c("#1b1f24") }
                TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: picker.listOpen = false }
            }
        }
    }
}
