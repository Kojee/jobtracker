import Foundation

/// The usual lifecycle of data a view loads from the core.
enum LoadState<Value> {
    case idle
    case loading
    case loaded(Value)
    case failed(AppError)

    var value: Value? {
        if case let .loaded(v) = self { return v }
        return nil
    }

    var error: AppError? {
        if case let .failed(e) = self { return e }
        return nil
    }

    var isLoading: Bool {
        if case .loading = self { return true }
        return false
    }
}
