// The system's Save and Open dialogs, for exporting and importing GPX files (FR-NAV-007, ADR-0009
// §4), or dashboards files (.owdash; Storage → Dashboards: `dashboards`), or
// opening a picture for the dashboard (`pictures`). Loaded only where there is
// a desktop to show them (Windows); a kiosk picks from a list in the app instead. Its own file,
// so QtQuick.Dialogs is needed only where it's loaded.
import QtQuick
import QtQuick.Dialogs

Item {
    id: picker

    property bool dashboards: false
    property bool pictures: false
    signal saveChosen(url file)
    signal openChosen(url file)

    // Ask where to save, starting in `folder` with the name `name`.
    function save(folder, name) {
        saveDialog.currentFolder = folder
        saveDialog.selectedFile = folder + "/" + name
        saveDialog.open()
    }
    function open(folder) {
        openDialog.currentFolder = folder
        openDialog.open()
    }

    FileDialog {
        id: saveDialog
        title: "Export"
        fileMode: FileDialog.SaveFile
        nameFilters: picker.dashboards ? ["Dashboards (*.owdash)"] : ["GPX files (*.gpx)"]
        defaultSuffix: picker.dashboards ? "owdash" : "gpx"
        onAccepted: picker.saveChosen(selectedFile)
    }
    FileDialog {
        id: openDialog
        title: picker.pictures ? "Choose a picture" : "Import"
        fileMode: FileDialog.OpenFile
        nameFilters: picker.pictures ? ["Pictures (*.png *.jpg *.jpeg)"]
                   : picker.dashboards ? ["Dashboards (*.owdash)", "All files (*)"] : ["GPX files (*.gpx)", "All files (*)"]
        onAccepted: picker.openChosen(selectedFile)
    }
}
