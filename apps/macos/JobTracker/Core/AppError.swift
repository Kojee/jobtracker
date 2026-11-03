import Foundation

/// A user-facing error. Every failure that crosses `CoreProviding` arrives as one of these.
struct AppError: Error, LocalizedError, Identifiable, Equatable, Sendable {
    enum Kind: String, Sendable {
        /// The record no longer exists (deleted elsewhere, e.g. by an agent through MCP).
        case notFound
        /// The input was rejected (bad date, unknown status...). The message says which field.
        case invalid
        /// Anything else from the core: database, filesystem, LaTeX, server.
        case failed
        /// The core is not open (still starting, failed to open, or running in previews).
        case unavailable
    }

    let id = UUID()
    let kind: Kind
    let message: String

    init(kind: Kind, message: String) {
        self.kind = kind
        self.message = message
    }

    init(_ error: Error) {
        switch error {
        case let e as AppError:
            self = e
        case let e as CoreError:
            switch e {
            case let .NotFound(message): self.init(kind: .notFound, message: message)
            case let .Invalid(message): self.init(kind: .invalid, message: message)
            case let .Failed(message): self.init(kind: .failed, message: message)
            }
        default:
            // Includes UniFFI's internal error for a Rust panic.
            self.init(kind: .failed, message: String(describing: error))
        }
    }

    static func unavailable(_ message: String = "The job tracker core is not open.") -> AppError {
        AppError(kind: .unavailable, message: message)
    }

    var title: String {
        switch kind {
        case .notFound: "Not found"
        case .invalid: "Invalid input"
        case .failed: "Something went wrong"
        case .unavailable: "Not available"
        }
    }

    var errorDescription: String? { message }

    static func == (lhs: AppError, rhs: AppError) -> Bool {
        lhs.kind == rhs.kind && lhs.message == rhs.message
    }
}
