// Test harness: preview_cli <file> <out.html> writes the page the Finder preview would show.
#import "preview_html.h"
int main(int argc, const char *argv[]) {
    @autoreleasepool {
        if (argc < 3) { fprintf(stderr, "usage: preview_cli <file.tsra|file.mpd> <out.html>\n"); return 2; }
        NSString *path = [NSString stringWithUTF8String:argv[1]];
        NSData *data = [NSData dataWithContentsOfFile:path];
        if (!data) { fprintf(stderr, "cannot read %s\n", argv[1]); return 1; }
        NSString *html = [path.pathExtension.lowercaseString isEqualToString:@"tsra"] ? TesseraArchiveHTML(data, path.lastPathComponent) : TesseraModelHTML(data, path.lastPathComponent, path);
        [html writeToFile:[NSString stringWithUTF8String:argv[2]] atomically:YES encoding:NSUTF8StringEncoding error:nil];
    }
    return 0;
}
