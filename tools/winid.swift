// 列出属于指定进程名的窗口编号（供 screencapture -l 只截这个窗口，不拍整个屏幕）
import CoreGraphics
import Foundation
let names = Array(CommandLine.arguments.dropFirst())
let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as! [[String: Any]]
for w in list {
    let owner = w[kCGWindowOwnerName as String] as? String ?? ""
    if names.contains(owner), let num = w[kCGWindowNumber as String] as? Int,
       let b = w[kCGWindowBounds as String] as? [String: Any],
       (b["Width"] as? Double ?? 0) > 200 {
        print(num)
    }
}
