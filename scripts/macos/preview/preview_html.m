#import "preview_html.h"
#include <zlib.h>
#include <pwd.h>
#include <sys/stat.h>
#include <limits.h>
#include <unistd.h>

// ---------------------------------------------------------------- a minimal zip reader (central directory, stored or deflated)

static uint16_t U16(const uint8_t *p) { return (uint16_t)(p[0] | (p[1] << 8)); }
static uint32_t U32(const uint8_t *p) { return (uint32_t)(p[0] | (p[1] << 8) | (p[2] << 16) | ((uint32_t)p[3] << 24)); }

// (a class and not a struct: a C struct holding an ARC object cannot be copied through NSValue)
@interface ZipEntry : NSObject
@property(nonatomic, copy) NSString *name;
@property(nonatomic) uint32_t method, compressed, size, offset;
@end
@implementation ZipEntry
@end

static NSArray<ZipEntry *> *ZipList(NSData *zip, NSMutableArray<NSString *> *names) {
    const uint8_t *b = zip.bytes; NSUInteger n = zip.length;
    if (n < 22) return @[];
    // the end-of-central-directory record, searched backwards
    NSInteger eocd = -1;
    for (NSInteger i = (NSInteger)n - 22; i >= 0 && i > (NSInteger)n - 22 - 65536; i--) {
        if (U32(b + i) == 0x06054b50) { eocd = i; break; }
    }
    if (eocd < 0) return @[];
    uint16_t count = U16(b + eocd + 10); uint32_t cd = U32(b + eocd + 16);
    NSMutableArray *out = [NSMutableArray array];
    NSUInteger p = cd;
    for (uint16_t i = 0; i < count && p + 46 <= n; i++) {
        if (U32(b + p) != 0x02014b50) break;
        uint16_t nameLen = U16(b + p + 28), extraLen = U16(b + p + 30), commentLen = U16(b + p + 32);
        if (p + 46 + nameLen > n) break;
        ZipEntry *e = [ZipEntry new];
        e.method = U16(b + p + 10); e.compressed = U32(b + p + 20); e.size = U32(b + p + 24); e.offset = U32(b + p + 42);
        e.name = [[NSString alloc] initWithBytes:b + p + 46 length:nameLen encoding:NSUTF8StringEncoding] ?: @"";
        [out addObject:e];
        [names addObject:e.name];
        p += 46 + nameLen + extraLen + commentLen;
    }
    return out;
}

static NSData *ZipRead(NSData *zip, NSString *name) {
    NSMutableArray *names = [NSMutableArray array];
    NSArray<ZipEntry *> *entries = ZipList(zip, names);
    const uint8_t *b = zip.bytes; NSUInteger n = zip.length;
    for (ZipEntry *e in entries) {
        if (![e.name isEqualToString:name]) continue;
        if (e.offset + 30 > n || U32(b + e.offset) != 0x04034b50) return nil;
        NSUInteger start = e.offset + 30 + U16(b + e.offset + 26) + U16(b + e.offset + 28);
        if (start + e.compressed > n || e.size > 64u * 1024 * 1024) return nil;
        if (e.method == 0) return [NSData dataWithBytes:b + start length:e.compressed];
        if (e.method != 8) return nil;
        NSMutableData *out = [NSMutableData dataWithLength:e.size];
        z_stream s = {0};
        s.next_in = (Bytef *)(b + start); s.avail_in = e.compressed; s.next_out = out.mutableBytes; s.avail_out = e.size;
        if (inflateInit2(&s, -15) != Z_OK) return nil;
        int r = inflate(&s, Z_FINISH);
        inflateEnd(&s);
        return (r == Z_STREAM_END || r == Z_OK) ? out : nil;
    }
    return nil;
}

static NSArray<NSString *> *ZipNames(NSData *zip) {
    NSMutableArray *names = [NSMutableArray array];
    ZipList(zip, names);
    return names;
}

// ---------------------------------------------------------------- the page

static NSString *Esc(NSString *s) {
    s = [s stringByReplacingOccurrencesOfString:@"&" withString:@"&amp;"];
    s = [s stringByReplacingOccurrencesOfString:@"<" withString:@"&lt;"];
    return [s stringByReplacingOccurrencesOfString:@">" withString:@"&gt;"];
}

static NSString *Page(NSString *kind, NSString *title, NSString *thumb, NSString *rows, NSString *chips) {
    NSMutableString *h = [NSMutableString string];
    [h appendString:@"<!doctype html><html><head><meta charset=\"utf-8\"><style>"
        ":root{color-scheme:light dark}"
        "body{margin:0;font:13px -apple-system,Helvetica,sans-serif;background:#f4f5f8;color:#1d1e24}"
        "@media(prefers-color-scheme:dark){body{background:#17181c;color:#ecedf2}.card{background:#23252b!important;border-color:#2e3038!important}.k{color:#8e91a0!important}.chip{background:#2c2f37!important}}"
        ".wrap{padding:22px 26px}.kind{font-size:11px;font-weight:700;letter-spacing:.08em;color:#f58b1f;text-transform:uppercase}"
        "h1{font-size:21px;margin:4px 0 14px}.card{background:#fff;border:1px solid #dfe1e8;border-radius:12px;padding:6px 16px;margin-bottom:14px}"
        "img.thumb{width:100%;border-radius:10px;display:block;margin:0 0 14px}"
        "table{border-collapse:collapse;width:100%}td{padding:7px 0;border-bottom:1px solid rgba(128,128,140,.18)}tr:last-child td{border:0}"
        ".k{color:#6a6d7a;width:38%}.chips{margin:2px 0 4px}.chip{display:inline-block;background:#e9ebf1;border-radius:999px;padding:3px 11px;margin:0 6px 6px 0;font-size:12px}"
        ".bricks{display:flex;gap:3px;margin-bottom:10px}.bricks i{display:block;width:26px;height:9px;border-radius:2px}"
        "</style></head><body><div class=\"wrap\">"
        "<div class=\"bricks\"><i style=\"background:#8b5cf6\"></i><i style=\"background:#16b26f\"></i><i style=\"background:#f58b1f\"></i><i style=\"background:#2f6fed\"></i></div>"];
    [h appendFormat:@"<div class=\"kind\">%@</div><h1>%@</h1>", Esc(kind), Esc(title)];
    if (thumb.length) [h appendFormat:@"<img class=\"thumb\" src=\"data:image/png;base64,%@\">", thumb];
    if (chips.length) [h appendFormat:@"<div class=\"chips\">%@</div>", chips];
    [h appendFormat:@"<div class=\"card\"><table>%@</table></div></div></body></html>", rows];
    return h;
}

static NSString *Row(NSString *k, NSString *v) { return [NSString stringWithFormat:@"<tr><td class=\"k\">%@</td><td>%@</td></tr>", Esc(k), Esc(v)]; }
static NSString *Chip(NSString *t) { return [NSString stringWithFormat:@"<span class=\"chip\">%@</span>", Esc(t)]; }

static NSDictionary *JSON(NSData *d) {
    if (!d) return nil;
    id o = [NSJSONSerialization JSONObjectWithData:d options:0 error:nil];
    return [o isKindOfClass:[NSDictionary class]] ? o : nil;
}

static NSString *ByteSize(NSUInteger n) {
    if (n >= 1 << 20) return [NSString stringWithFormat:@"%.1f MB", n / 1048576.0];
    if (n >= 1 << 10) return [NSString stringWithFormat:@"%.0f KB", n / 1024.0];
    return [NSString stringWithFormat:@"%lu B", (unsigned long)n];
}

NSString *TesseraArchiveHTML(NSData *zip, NSString *fileName) {
    NSDictionary *manifest = JSON(ZipRead(zip, @"manifest.json"));
    if (!manifest) return Page(@"Tessera", fileName, nil, Row(@"", @"This is not a readable Tessera archive."), nil);
    NSArray<NSString *> *names = ZipNames(zip);
    NSString *modelFile = nil;
    for (NSString *n in names) if ([n hasPrefix:@"model/"] && n.length > 6) modelFile = n;
    NSDictionary *anim = JSON(ZipRead(zip, @"animation.json")), *cams = JSON(ZipRead(zip, @"cameras.json")), *stage = JSON(ZipRead(zip, @"stage.json"));
    NSMutableString *chips = [NSMutableString string];
    if (modelFile) [chips appendString:Chip(@"Model")];
    if (stage) [chips appendString:Chip(@"Staging")];
    if (cams) [chips appendString:Chip(@"Cameras")];
    if (anim) [chips appendString:Chip(@"Animation")];
    if ([names containsObject:@"notice.json"]) [chips appendString:Chip(@"Instructions")];
    NSMutableString *rows = [NSMutableString string];
    NSString *name = manifest[@"name"]; if (![name isKindOfClass:[NSString class]] || !name.length) name = fileName;
    if ([manifest[@"model_name"] isKindOfClass:[NSString class]]) [rows appendString:Row(@"Model", manifest[@"model_name"])];
    if (modelFile) {
        for (ZipEntry *e in ZipList(zip, [NSMutableArray array])) {
            if ([e.name isEqualToString:modelFile]) [rows appendString:Row(@"Model file", [NSString stringWithFormat:@"%@ (%@)", [modelFile lastPathComponent], ByteSize(e.size)])];
        }
    } else {
        [rows appendString:Row(@"Model file", @"not included: open it on a model")];
    }
    if ([stage[@"preset"] isKindOfClass:[NSString class]] && [stage[@"preset"] length]) [rows appendString:Row(@"Staging", stage[@"preset"])];
    NSArray *cameras = cams[@"cameras"];
    if ([cameras isKindOfClass:[NSArray class]]) [rows appendString:Row(@"Cameras", [NSString stringWithFormat:@"%lu", (unsigned long)cameras.count])];
    NSDictionary *tl = anim[@"timeline"];
    if ([tl isKindOfClass:[NSDictionary class]]) {
        double dur = [tl[@"duration"] doubleValue], fps = [tl[@"fps"] doubleValue];
        NSUInteger tracks = [tl[@"tracks"] isKindOfClass:[NSArray class]] ? [tl[@"tracks"] count] : 0, cuts = [tl[@"cuts"] isKindOfClass:[NSArray class]] ? [tl[@"cuts"] count] : 0;
        [rows appendString:Row(@"Animation", [NSString stringWithFormat:@"%.1f s at %.0f fps", dur, fps])];
        [rows appendString:Row(@"Tracks and cuts", [NSString stringWithFormat:@"%lu tracks, %lu cuts", (unsigned long)tracks, (unsigned long)cuts])];
    }
    if ([manifest[@"app"] isKindOfClass:[NSString class]]) [rows appendString:Row(@"Made with", manifest[@"app"])];
    NSData *png = ZipRead(zip, @"thumbnail.png");
    return Page(@"Tessera composition", name, png ? [png base64EncodedStringWithOptions:0] : nil, rows, chips);
}

// The picture the program made of the model at `path`, if any: ~/Library/Caches/Tessera/thumbnails/<key>.png, the key being the FNV-1a
// 64 of "<real path>|<seconds>|<bytes>" (the sandbox is allowed to read that folder, see preview.entitlements).
static NSData *CachedPicture(NSString *path) {
    if (!path.length) return nil;
    char real[PATH_MAX];
    if (!realpath(path.fileSystemRepresentation, real)) return nil;
    struct stat st;
    if (stat(real, &st) != 0) return nil;
    const char *key = [[NSString stringWithFormat:@"%s|%lld|%lld", real, (long long)st.st_mtimespec.tv_sec, (long long)st.st_size] UTF8String];
    uint64_t h = 0xcbf29ce484222325ULL;
    for (const unsigned char *c = (const unsigned char *)key; *c; c++) { h ^= *c; h *= 0x100000001b3ULL; }
    struct passwd *pw = getpwuid(getuid());
    NSString *home = pw ? [NSString stringWithUTF8String:pw->pw_dir] : NSHomeDirectory();
    return [NSData dataWithContentsOfFile:[NSString stringWithFormat:@"%@/Library/Caches/Tessera/thumbnails/%016llx.png", home, (unsigned long long)h]];
}

NSString *TesseraModelHTML(NSData *data, NSString *fileName, NSString *path) {
    NSString *text = [[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding] ?: [[NSString alloc] initWithData:data encoding:NSISOLatin1StringEncoding] ?: @"";
    NSUInteger files = 0, parts = 0, steps = 0;
    NSString *name = nil, *author = nil, *title = nil;
    __block BOOL inFirstFile = NO;
    for (NSString *raw in [text componentsSeparatedByCharactersInSet:[NSCharacterSet newlineCharacterSet]]) {
        NSString *l = [raw stringByTrimmingCharactersInSet:[NSCharacterSet whitespaceCharacterSet]];
        if ([l hasPrefix:@"0 FILE "]) { files++; inFirstFile = (files == 1); continue; }
        if ([l hasPrefix:@"0 STEP"]) { steps++; continue; }
        if ([l hasPrefix:@"1 "]) {
            NSString *last = [[l componentsSeparatedByString:@" "] lastObject].lowercaseString;
            if ([last hasSuffix:@".dat"]) parts++;
            continue;
        }
        if (!title && inFirstFile && [l hasPrefix:@"0 "] && ![l hasPrefix:@"0 Name:"] && ![l hasPrefix:@"0 Author:"] && ![l hasPrefix:@"0 !"] && ![l hasPrefix:@"0 //"] && l.length > 2) title = [l substringFromIndex:2];
        if (!name && [l hasPrefix:@"0 Name:"]) name = [[l substringFromIndex:7] stringByTrimmingCharactersInSet:[NSCharacterSet whitespaceCharacterSet]];
        if (!author && [l hasPrefix:@"0 Author:"]) author = [[l substringFromIndex:9] stringByTrimmingCharactersInSet:[NSCharacterSet whitespaceCharacterSet]];
    }
    if (!files) { files = 1; }
    NSMutableString *rows = [NSMutableString string];
    if (name.length) [rows appendString:Row(@"Name", name)];
    if (author.length) [rows appendString:Row(@"Author", author)];
    [rows appendString:Row(@"Sub-models", [NSString stringWithFormat:@"%lu", (unsigned long)files])];
    [rows appendString:Row(@"Parts placed", [NSString stringWithFormat:@"%lu", (unsigned long)parts])];
    if (steps) [rows appendString:Row(@"Steps", [NSString stringWithFormat:@"%lu", (unsigned long)steps])];
    [rows appendString:Row(@"File size", ByteSize(data.length)) ];
    // the model's own name (`10283 - main.ldr`) reads better than the first comment line (`main`)
    NSString *shown = name.length ? [name stringByDeletingPathExtension] : (title.length ? title : fileName);
    NSData *picture = CachedPicture(path);
    return Page(@"LDraw model", shown, picture ? [picture base64EncodedStringWithOptions:0] : nil, rows, nil);
}
