import Foundation

/// Any JSON: what goes to the engine, and the parts of its answers that have no shape of their own.
public enum JSON: Codable, Hashable, Sendable {
    case null, bool(Bool), int(Int), number(Double), string(String), array([JSON]), object([String: JSON])

    public init(from decoder: Decoder) throws {
        let one = try decoder.singleValueContainer()
        if one.decodeNil() { self = .null }
        else if let value = try? one.decode(Bool.self) { self = .bool(value) }
        else if let value = try? one.decode(Int.self) { self = .int(value) }
        else if let value = try? one.decode(Double.self) { self = .number(value) }
        else if let value = try? one.decode(String.self) { self = .string(value) }
        else if let value = try? one.decode([JSON].self) { self = .array(value) }
        else { self = .object(try one.decode([String: JSON].self)) }
    }

    public func encode(to encoder: Encoder) throws {
        var one = encoder.singleValueContainer()
        switch self {
        case .null: try one.encodeNil()
        case .bool(let value): try one.encode(value)
        case .int(let value): try one.encode(value)
        case .number(let value): try one.encode(value)
        case .string(let value): try one.encode(value)
        case .array(let value): try one.encode(value)
        case .object(let value): try one.encode(value)
        }
    }

    public subscript(key: String) -> JSON? {
        guard case .object(let all) = self, let found = all[key], found != .null else { return nil }
        return found
    }

    public subscript(at: Int) -> JSON? {
        guard case .array(let all) = self, all.indices.contains(at) else { return nil }
        return all[at]
    }

    public var string: String? { if case .string(let value) = self { value } else { nil } }
    public var bool: Bool? { if case .bool(let value) = self { value } else { nil } }
    public var array: [JSON]? { if case .array(let value) = self { value } else { nil } }
    public var object: [String: JSON]? { if case .object(let value) = self { value } else { nil } }
    public var int: Int? {
        switch self {
        case .int(let value): value
        case .number(let value): Int(exactly: value.rounded())
        default: nil
        }
    }
    public var number: Double? {
        switch self {
        case .int(let value): Double(value)
        case .number(let value): value
        default: nil
        }
    }

    /// Reads it as one of the shapes in this module.
    public func read<T: Decodable>(_ type: T.Type) throws -> T { try Wire.read(type, from: Wire.write(self)) }
}

extension JSON: ExpressibleByStringLiteral, ExpressibleByStringInterpolation, ExpressibleByBooleanLiteral, ExpressibleByIntegerLiteral,
    ExpressibleByFloatLiteral, ExpressibleByArrayLiteral, ExpressibleByDictionaryLiteral, ExpressibleByNilLiteral
{
    public init(stringLiteral value: String) { self = .string(value) }
    public init(booleanLiteral value: Bool) { self = .bool(value) }
    public init(integerLiteral value: Int) { self = .int(value) }
    public init(floatLiteral value: Double) { self = .number(value) }
    public init(arrayLiteral elements: JSON...) { self = .array(elements) }
    public init(dictionaryLiteral elements: (String, JSON)...) { self = .object(Dictionary(elements) { _, last in last }) }
    public init(nilLiteral: ()) { self = .null }

    public init(_ value: String?) { self = value.map(JSON.string) ?? .null }
    public init(_ value: Int?) { self = value.map(JSON.int) ?? .null }
    public init(_ value: Bool) { self = .bool(value) }
    public init(_ values: [String]) { self = .array(values.map(JSON.string)) }
}

/// How the engine's JSON is read and written.
public enum Wire {
    public static func read<T: Decodable>(_ type: T.Type, from data: Data) throws -> T {
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        return try decoder.decode(type, from: data)
    }

    public static func write(_ json: JSON) throws -> Data { try JSONEncoder().encode(json) }

    /// `{"call": name, "with": with}`.
    public static func request(_ name: String, _ with: JSON) throws -> Data { try write(["call": .string(name), "with": with]) }

    /// One of the engine's commands: nothing with it, one thing, or several.
    public static func command(_ name: String, _ with: [JSON]) -> JSON {
        switch with.count {
        case 0: .string(name)
        case 1: .object([name: with[0]])
        default: .object([name: .array(with)])
        }
    }
}

/// The engine's answer to a call: `{"ok": …}` or `{"error": "…"}`.
public struct Answer<T: Decodable>: Decodable {
    public let ok: T?
    public let error: String?
}

/// The engine could not do what was asked; the words are for the person.
public struct EngineError: LocalizedError, Equatable {
    public let words: String
    public init(_ words: String) { self.words = words }
    public var errorDescription: String? { words }
}

// What the engine leaves out is empty, off or zero, as the Windows window reads it too: one field less in a message must
// never cost the whole of it. Swift's own reading, which it writes for every shape below, comes through these.
extension KeyedDecodingContainer {
    func decode(_ type: Bool.Type, forKey key: Key) throws -> Bool { try decodeIfPresent(type, forKey: key) ?? false }
    func decode(_ type: Int.Type, forKey key: Key) throws -> Int { try decodeIfPresent(type, forKey: key) ?? 0 }
    func decode(_ type: Double.Type, forKey key: Key) throws -> Double { try decodeIfPresent(type, forKey: key) ?? 0 }
    func decode(_ type: String.Type, forKey key: Key) throws -> String { try decodeIfPresent(type, forKey: key) ?? "" }
    func decode<T: Decodable>(_ type: [T].Type, forKey key: Key) throws -> [T] { try decodeIfPresent(type, forKey: key) ?? [] }
    func decode<T: Decodable>(_ type: [String: T].Type, forKey key: Key) throws -> [String: T] { try decodeIfPresent(type, forKey: key) ?? [:] }
}
