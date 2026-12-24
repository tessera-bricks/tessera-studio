// The HTML of the Finder's preview of a Tessera composition (.tsra) and of an LDraw model (.mpd / .ldr). No Quick Look here, so it
// can be tested on its own (see preview_cli.m).
#import <Foundation/Foundation.h>

// The page for the bytes of a .tsra (a zip: manifest.json, model/, stage.json, cameras.json, animation.json, notice.json, thumbnail.png).
NSString *TesseraArchiveHTML(NSData *zip, NSString *fileName);
// The page for the text of an LDraw model: its name, author, how many sub-models, parts and steps, and its picture when the program made one
// (`path` is the file: the picture is looked up in the cache by the file's path, date and size, like tessera-studio's `thumbs.rs`).
NSString *TesseraModelHTML(NSData *text, NSString *fileName, NSString *path);
