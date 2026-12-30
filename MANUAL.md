# SPEKTHERUM(1) User's Guide | Version 1.1.0

## NAME

Spektherum - Acoustic Spectrum Analyser

## SYNOPSIS

`spektherum` [*OPTION* *...*] \[*FILE*] \[*PNG*] \[*WIDTH*] \[*HEIGHT*]

## DESCRIPTION

*Spektherum* (pronounced *spek-teh-HEH-rum*, `/ˌspɛk.təˈhɛ.rəm/`, stress on the third syllable) generates a spectrogram for the input audio file. Its name is inspired by the color spectrum and the audiophile jargon used to describe tonal character and coloration—such as *bright*, *warm*, *dark*, *cold*, *colored*, and *neutral*.

## ARGUMENTS

`FILE`
:   Audio file to be analyzed.

`PNG`
:   Write spectrogram to this PNG file then exit.

`WIDTH`
:   Initial width of the spectrum in pixels.

`HEIGHT`
:   Initial height of the spectrum in pixels.

## OPTIONS

`-h`, `--help`
:   Output the help message then quit.

`-V`, `--version`
:   Output version information then quit.

## KEYBINDINGS

### Notes

On macOS use the Command key instead of Ctrl.

### Menu

`Ctrl-O`
:   Open a new audio file.

`Ctrl-S`
:   Open the Save Spectrogram dialog to export the spectrogram as PNG, JPEG, WebP, or BMP with selectable resolution presets (`Canvas`, `HD`, `Full HD`, `QHD`, `4K UHD`, or `Custom`). Disabled when no audio file or spectrogram data is loaded.

`Ctrl-Shift-S`
:   Save edited metadata tags to the audio file after confirming the irreversible-save warning dialog.

`Ctrl-E`
:   Show the preferences dialog (display options and default spectrogram export folder, naming template, and format).

`Ctrl-Q`
:   Quit *Spektherum*.

`Esc`
:   Close the active menu, context menu, or popup dialog window.

`F1`
:   Open online manual in the browser.

`Shift-F1`
:   Show the about dialog.

### Text Editing & Interaction

`Ctrl-Z`, `Ctrl-Y` / `Ctrl-Shift-Z`
:   Undo or redo edits in metadata tag fields and dialog text inputs.

Mouse
:   Drag and drop an audio file onto the window (Wayland and X11), double-click the empty spectrogram area to open a file, drag the splitter bar to resize the `ffprobe` file information panel (double-click to reset), or right-click text and inputs for Copy/Cut/Paste/Undo/Redo actions.

### Spectrogram

`c`, `C`
:   Change the audio channel.

`f`, `F`
:   Change the DFT window function.

`l`, `L`
:   Change the lower limit of the dynamic range in dBFS.

`p`, `P`
:   Change the palette.

`s`, `S`
:   Change the audio stream.

`u`, `U`
:   Change the upper limit of the dynamic range in dBFS.

`w`, `W`
:   Change the DFT window size.

## FILES

*~/.config/spektherum/preferences*
:   The configuration file for *Spektherum*, stored in a simple INI format with `[general]` display/window settings and `[export]` spectrogram save defaults (save folder falling back to `~/Documents`, filename template, and image format).

## AUTHORS

Alexander Kojevnikov <alexander@kojevnikov.com>. Other contributors are listed
in the NOTICE.md file distributed with the source code.

## DISTRIBUTION

The latest version of *Spektherum* may be downloaded from <https://github.com/rpratama-codes/spektherum>.
