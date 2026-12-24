// The Finder's preview (space bar, Quick Look) of a Tessera composition (.tsra) and of an LDraw model (.mpd / .ldr), without starting
// the program: a Quick Look Preview extension that answers with the page of preview_html.m.
#import <Cocoa/Cocoa.h>
#import <QuickLookUI/QuickLookUI.h>
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>
#import "preview_html.h"

@interface PreviewProvider : QLPreviewProvider <QLPreviewingController>
@end

// A line in the extension's own temporary folder (the Finder shows nothing when a preview fails: this is how to see why).
static void Trace(NSString *line) {
    if (!getenv("TESSERA_PREVIEW_TRACE") && ![[NSFileManager defaultManager] fileExistsAtPath:[NSTemporaryDirectory() stringByAppendingPathComponent:@"trace-on"]]) return;
    NSString *path = [NSTemporaryDirectory() stringByAppendingPathComponent:@"preview.log"];
    NSFileHandle *h = [NSFileHandle fileHandleForWritingAtPath:path];
    if (!h) { [@"" writeToFile:path atomically:YES encoding:NSUTF8StringEncoding error:nil]; h = [NSFileHandle fileHandleForWritingAtPath:path]; }
    [h seekToEndOfFile];
    [h writeData:[[line stringByAppendingString:@"\n"] dataUsingEncoding:NSUTF8StringEncoding]];
    [h closeFile];
}

@implementation PreviewProvider

- (void)providePreviewForFileRequest:(QLFilePreviewRequest *)request completionHandler:(void (^)(QLPreviewReply *_Nullable, NSError *_Nullable))handler {
    NSURL *url = request.fileURL;
    Trace([NSString stringWithFormat:@"request %@", url.path]);
    NSError *readError = nil;
    NSData *data = [NSData dataWithContentsOfURL:url options:NSDataReadingMappedIfSafe error:&readError];
    Trace([NSString stringWithFormat:@"read %lu bytes, error %@", (unsigned long)data.length, readError]);
    if (!data) {
        handler(nil, [NSError errorWithDomain:NSCocoaErrorDomain code:NSFileReadUnknownError userInfo:nil]);
        return;
    }
    BOOL archive = [url.pathExtension.lowercaseString isEqualToString:@"tsra"];
    NSString *html = archive ? TesseraArchiveHTML(data, url.lastPathComponent) : TesseraModelHTML(data, url.lastPathComponent, url.path);
    NSData *page = [html dataUsingEncoding:NSUTF8StringEncoding];
    Trace([NSString stringWithFormat:@"page %lu bytes", (unsigned long)page.length]);
    QLPreviewReply *reply = [[QLPreviewReply alloc] initWithDataOfContentType:UTTypeHTML contentSize:CGSizeMake(620, 700) dataCreationBlock:^NSData *(QLPreviewReply *r, NSError **error) {
        Trace(@"data block");
        return page;
    }];
    reply.stringEncoding = NSUTF8StringEncoding;
    Trace(@"reply sent");
    handler(reply, nil);
}

@end
