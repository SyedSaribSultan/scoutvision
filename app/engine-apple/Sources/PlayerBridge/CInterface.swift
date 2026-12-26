// The C functions of docs/CONTRACT.md, called by the Rust shell.
// All of them run on the main thread, except sv_probe, sv_still, sv_cover and sv_preview (a worker thread) and sv_free (any thread).
// Pointers cross into the main actor as plain numbers: the caller is already on the main thread.
import AppKit

/// Returns null, or an error text to free. The callback's text is only valid during the call.
@_cdecl("sv_attach")
public func svAttach(
    _ window: UnsafeMutableRawPointer?, _ onEvent: @convention(c) (UnsafePointer<CChar>) -> Void
) -> UnsafeMutablePointer<CChar>? {
    let windowAddress = UInt(bitPattern: window)
    let callbackAddress = UInt(bitPattern: unsafeBitCast(onEvent, to: UnsafeRawPointer.self))
    let error: String? = MainActor.assumeIsolated {
        guard let pointer = UnsafeRawPointer(bitPattern: windowAddress),
              let callback = UnsafeRawPointer(bitPattern: callbackAddress) else { return "no window" }
        return EngineHost.shared.attach(
            window: Unmanaged<NSWindow>.fromOpaque(pointer).takeUnretainedValue(),
            onEvent: unsafeBitCast(callback, to: EngineHost.Callback.self))
    }
    return error.flatMap { strdup($0) }
}

/// Reads a file without playing it. Blocks.
@_cdecl("sv_probe")
public func svProbe(_ path: UnsafePointer<CChar>) -> UnsafeMutablePointer<CChar>? {
    let path = String(cString: path)
    do { return strdup(json(try FileFacts.read(path: path).probe)) } catch {
        return strdup(json(["error": error.localizedDescription]))
    }
}

/// Writes a small JPEG of one moment. Blocks for up to 10 seconds.
@_cdecl("sv_still")
public func svStill(
    _ path: UnsafePointer<CChar>, _ seconds: Double, _ output: UnsafePointer<CChar>
) -> UnsafeMutablePointer<CChar>? {
    do { try Still.write(path: String(cString: path), seconds: seconds, to: String(cString: output)) } catch {
        return strdup(error.localizedDescription)
    }
    return nil
}

/// Writes a small JPEG that stands for the whole film. Blocks for a few seconds.
@_cdecl("sv_cover")
public func svCover(
    _ path: UnsafePointer<CChar>, _ duration: Double, _ output: UnsafePointer<CChar>
) -> UnsafeMutablePointer<CChar>? {
    do { try Still.writeCover(path: String(cString: path), duration: duration, to: String(cString: output)) } catch {
        return strdup(error.localizedDescription)
    }
    return nil
}

/// Writes a tiny JPEG for the timeline. Blocks for a moment.
@_cdecl("sv_preview")
public func svPreview(
    _ path: UnsafePointer<CChar>, _ seconds: Double, _ output: UnsafePointer<CChar>
) -> UnsafeMutablePointer<CChar>? {
    do { try Still.writePreview(path: String(cString: path), seconds: seconds, to: String(cString: output)) } catch {
        return strdup(error.localizedDescription)
    }
    return nil
}

@_cdecl("sv_open")
public func svOpen(_ text: UnsafePointer<CChar>) {
    let data = Data(String(cString: text).utf8)
    MainActor.assumeIsolated {
        do { EngineHost.shared.open(try JSONDecoder().decode(EngineOpen.self, from: data)) } catch {
            EngineHost.shared.fail(.init(kind: .other, message: "The open message could not be read: \(error)"))
        }
    }
}

@_cdecl("sv_command")
public func svCommand(_ text: UnsafePointer<CChar>) {
    let data = Data(String(cString: text).utf8)
    MainActor.assumeIsolated {
        // A command this engine does not know is a mistake in the caller. It must not end the film.
        do { EngineHost.shared.perform(try JSONDecoder().decode(Command.self, from: data)) } catch {
            NSLog("PlayerBridge: command not understood: %@", String(describing: error))
        }
    }
}

@_cdecl("sv_snapshot")
public func svSnapshot() -> UnsafeMutablePointer<CChar>? {
    let text: String = MainActor.assumeIsolated { json(EngineHost.shared.snapshot()) }
    return strdup(text)
}

@_cdecl("sv_free")
public func svFree(_ text: UnsafeMutablePointer<CChar>?) { free(text) }
