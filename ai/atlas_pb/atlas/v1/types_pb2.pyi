from google.protobuf.internal import containers as _containers
from google.protobuf.internal import enum_type_wrapper as _enum_type_wrapper
from google.protobuf import descriptor as _descriptor
from google.protobuf import message as _message
from collections.abc import Iterable as _Iterable, Mapping as _Mapping
from typing import ClassVar as _ClassVar, Optional as _Optional, Union as _Union

DESCRIPTOR: _descriptor.FileDescriptor

class Side(int, metaclass=_enum_type_wrapper.EnumTypeWrapper):
    __slots__ = ()
    SIDE_UNSPECIFIED: _ClassVar[Side]
    SIDE_BUY: _ClassVar[Side]
    SIDE_SELL: _ClassVar[Side]

class OrderType(int, metaclass=_enum_type_wrapper.EnumTypeWrapper):
    __slots__ = ()
    ORDER_TYPE_UNSPECIFIED: _ClassVar[OrderType]
    ORDER_TYPE_LIMIT: _ClassVar[OrderType]
    ORDER_TYPE_MARKET: _ClassVar[OrderType]
    ORDER_TYPE_IOC: _ClassVar[OrderType]
    ORDER_TYPE_FOK: _ClassVar[OrderType]
    ORDER_TYPE_POST_ONLY: _ClassVar[OrderType]
    ORDER_TYPE_STOP_LIMIT: _ClassVar[OrderType]
    ORDER_TYPE_STOP_MARKET: _ClassVar[OrderType]

class TimeInForce(int, metaclass=_enum_type_wrapper.EnumTypeWrapper):
    __slots__ = ()
    TIME_IN_FORCE_UNSPECIFIED: _ClassVar[TimeInForce]
    TIME_IN_FORCE_GTC: _ClassVar[TimeInForce]
    TIME_IN_FORCE_DAY: _ClassVar[TimeInForce]
    TIME_IN_FORCE_IOC: _ClassVar[TimeInForce]
    TIME_IN_FORCE_FOK: _ClassVar[TimeInForce]
    TIME_IN_FORCE_GTD: _ClassVar[TimeInForce]
    TIME_IN_FORCE_OPG: _ClassVar[TimeInForce]

class ExecType(int, metaclass=_enum_type_wrapper.EnumTypeWrapper):
    __slots__ = ()
    EXEC_TYPE_UNSPECIFIED: _ClassVar[ExecType]
    EXEC_TYPE_NEW: _ClassVar[ExecType]
    EXEC_TYPE_PARTIAL_FILL: _ClassVar[ExecType]
    EXEC_TYPE_FILL: _ClassVar[ExecType]
    EXEC_TYPE_CANCELED: _ClassVar[ExecType]
    EXEC_TYPE_REPLACED: _ClassVar[ExecType]
    EXEC_TYPE_REJECTED: _ClassVar[ExecType]
    EXEC_TYPE_EXPIRED: _ClassVar[ExecType]

class RejectReason(int, metaclass=_enum_type_wrapper.EnumTypeWrapper):
    __slots__ = ()
    REJECT_REASON_UNSPECIFIED: _ClassVar[RejectReason]
    REJECT_REASON_INVALID_TICK_SIZE: _ClassVar[RejectReason]
    REJECT_REASON_QTY_TOO_SMALL: _ClassVar[RejectReason]
    REJECT_REASON_QTY_TOO_LARGE: _ClassVar[RejectReason]
    REJECT_REASON_PRICE_OUT_OF_BAND: _ClassVar[RejectReason]
    REJECT_REASON_OVER_MAX_NOTIONAL: _ClassVar[RejectReason]
    REJECT_REASON_OVER_MAX_POSITION: _ClassVar[RejectReason]
    REJECT_REASON_DAILY_LOSS_EXCEEDED: _ClassVar[RejectReason]
    REJECT_REASON_KILL_SWITCH_ACTIVE: _ClassVar[RejectReason]
    REJECT_REASON_POST_ONLY_WOULD_CROSS: _ClassVar[RejectReason]
    REJECT_REASON_SELF_TRADE_PREVENTED: _ClassVar[RejectReason]
    REJECT_REASON_UNKNOWN_SYMBOL: _ClassVar[RejectReason]
    REJECT_REASON_DUPLICATE_CLIENT_ORDER_ID: _ClassVar[RejectReason]
    REJECT_REASON_INTERNAL_ERROR: _ClassVar[RejectReason]
SIDE_UNSPECIFIED: Side
SIDE_BUY: Side
SIDE_SELL: Side
ORDER_TYPE_UNSPECIFIED: OrderType
ORDER_TYPE_LIMIT: OrderType
ORDER_TYPE_MARKET: OrderType
ORDER_TYPE_IOC: OrderType
ORDER_TYPE_FOK: OrderType
ORDER_TYPE_POST_ONLY: OrderType
ORDER_TYPE_STOP_LIMIT: OrderType
ORDER_TYPE_STOP_MARKET: OrderType
TIME_IN_FORCE_UNSPECIFIED: TimeInForce
TIME_IN_FORCE_GTC: TimeInForce
TIME_IN_FORCE_DAY: TimeInForce
TIME_IN_FORCE_IOC: TimeInForce
TIME_IN_FORCE_FOK: TimeInForce
TIME_IN_FORCE_GTD: TimeInForce
TIME_IN_FORCE_OPG: TimeInForce
EXEC_TYPE_UNSPECIFIED: ExecType
EXEC_TYPE_NEW: ExecType
EXEC_TYPE_PARTIAL_FILL: ExecType
EXEC_TYPE_FILL: ExecType
EXEC_TYPE_CANCELED: ExecType
EXEC_TYPE_REPLACED: ExecType
EXEC_TYPE_REJECTED: ExecType
EXEC_TYPE_EXPIRED: ExecType
REJECT_REASON_UNSPECIFIED: RejectReason
REJECT_REASON_INVALID_TICK_SIZE: RejectReason
REJECT_REASON_QTY_TOO_SMALL: RejectReason
REJECT_REASON_QTY_TOO_LARGE: RejectReason
REJECT_REASON_PRICE_OUT_OF_BAND: RejectReason
REJECT_REASON_OVER_MAX_NOTIONAL: RejectReason
REJECT_REASON_OVER_MAX_POSITION: RejectReason
REJECT_REASON_DAILY_LOSS_EXCEEDED: RejectReason
REJECT_REASON_KILL_SWITCH_ACTIVE: RejectReason
REJECT_REASON_POST_ONLY_WOULD_CROSS: RejectReason
REJECT_REASON_SELF_TRADE_PREVENTED: RejectReason
REJECT_REASON_UNKNOWN_SYMBOL: RejectReason
REJECT_REASON_DUPLICATE_CLIENT_ORDER_ID: RejectReason
REJECT_REASON_INTERNAL_ERROR: RejectReason

class Price(_message.Message):
    __slots__ = ("value",)
    VALUE_FIELD_NUMBER: _ClassVar[int]
    value: str
    def __init__(self, value: _Optional[str] = ...) -> None: ...

class Qty(_message.Message):
    __slots__ = ("value",)
    VALUE_FIELD_NUMBER: _ClassVar[int]
    value: str
    def __init__(self, value: _Optional[str] = ...) -> None: ...

class Symbol(_message.Message):
    __slots__ = ("value",)
    VALUE_FIELD_NUMBER: _ClassVar[int]
    value: str
    def __init__(self, value: _Optional[str] = ...) -> None: ...

class ClientOrderId(_message.Message):
    __slots__ = ("value",)
    VALUE_FIELD_NUMBER: _ClassVar[int]
    value: str
    def __init__(self, value: _Optional[str] = ...) -> None: ...

class OrderId(_message.Message):
    __slots__ = ("raw",)
    RAW_FIELD_NUMBER: _ClassVar[int]
    raw: int
    def __init__(self, raw: _Optional[int] = ...) -> None: ...

class Timestamp(_message.Message):
    __slots__ = ("nanos",)
    NANOS_FIELD_NUMBER: _ClassVar[int]
    nanos: int
    def __init__(self, nanos: _Optional[int] = ...) -> None: ...

class Order(_message.Message):
    __slots__ = ("id", "client_id", "symbol", "side", "order_type", "tif", "price", "qty", "filled_qty", "created_at")
    ID_FIELD_NUMBER: _ClassVar[int]
    CLIENT_ID_FIELD_NUMBER: _ClassVar[int]
    SYMBOL_FIELD_NUMBER: _ClassVar[int]
    SIDE_FIELD_NUMBER: _ClassVar[int]
    ORDER_TYPE_FIELD_NUMBER: _ClassVar[int]
    TIF_FIELD_NUMBER: _ClassVar[int]
    PRICE_FIELD_NUMBER: _ClassVar[int]
    QTY_FIELD_NUMBER: _ClassVar[int]
    FILLED_QTY_FIELD_NUMBER: _ClassVar[int]
    CREATED_AT_FIELD_NUMBER: _ClassVar[int]
    id: OrderId
    client_id: ClientOrderId
    symbol: Symbol
    side: Side
    order_type: OrderType
    tif: TimeInForce
    price: Price
    qty: Qty
    filled_qty: Qty
    created_at: Timestamp
    def __init__(self, id: _Optional[_Union[OrderId, _Mapping]] = ..., client_id: _Optional[_Union[ClientOrderId, _Mapping]] = ..., symbol: _Optional[_Union[Symbol, _Mapping]] = ..., side: _Optional[_Union[Side, str]] = ..., order_type: _Optional[_Union[OrderType, str]] = ..., tif: _Optional[_Union[TimeInForce, str]] = ..., price: _Optional[_Union[Price, _Mapping]] = ..., qty: _Optional[_Union[Qty, _Mapping]] = ..., filled_qty: _Optional[_Union[Qty, _Mapping]] = ..., created_at: _Optional[_Union[Timestamp, _Mapping]] = ...) -> None: ...

class Fill(_message.Message):
    __slots__ = ("trade_id", "symbol", "maker_order_id", "taker_order_id", "taker_side", "price", "qty", "ts")
    TRADE_ID_FIELD_NUMBER: _ClassVar[int]
    SYMBOL_FIELD_NUMBER: _ClassVar[int]
    MAKER_ORDER_ID_FIELD_NUMBER: _ClassVar[int]
    TAKER_ORDER_ID_FIELD_NUMBER: _ClassVar[int]
    TAKER_SIDE_FIELD_NUMBER: _ClassVar[int]
    PRICE_FIELD_NUMBER: _ClassVar[int]
    QTY_FIELD_NUMBER: _ClassVar[int]
    TS_FIELD_NUMBER: _ClassVar[int]
    trade_id: int
    symbol: Symbol
    maker_order_id: OrderId
    taker_order_id: OrderId
    taker_side: Side
    price: Price
    qty: Qty
    ts: Timestamp
    def __init__(self, trade_id: _Optional[int] = ..., symbol: _Optional[_Union[Symbol, _Mapping]] = ..., maker_order_id: _Optional[_Union[OrderId, _Mapping]] = ..., taker_order_id: _Optional[_Union[OrderId, _Mapping]] = ..., taker_side: _Optional[_Union[Side, str]] = ..., price: _Optional[_Union[Price, _Mapping]] = ..., qty: _Optional[_Union[Qty, _Mapping]] = ..., ts: _Optional[_Union[Timestamp, _Mapping]] = ...) -> None: ...

class ExecutionReport(_message.Message):
    __slots__ = ("exec_type", "order_id", "symbol", "side", "cumulative_filled", "last_fill_qty", "last_fill_price", "remaining", "reject_reason", "ts")
    EXEC_TYPE_FIELD_NUMBER: _ClassVar[int]
    ORDER_ID_FIELD_NUMBER: _ClassVar[int]
    SYMBOL_FIELD_NUMBER: _ClassVar[int]
    SIDE_FIELD_NUMBER: _ClassVar[int]
    CUMULATIVE_FILLED_FIELD_NUMBER: _ClassVar[int]
    LAST_FILL_QTY_FIELD_NUMBER: _ClassVar[int]
    LAST_FILL_PRICE_FIELD_NUMBER: _ClassVar[int]
    REMAINING_FIELD_NUMBER: _ClassVar[int]
    REJECT_REASON_FIELD_NUMBER: _ClassVar[int]
    TS_FIELD_NUMBER: _ClassVar[int]
    exec_type: ExecType
    order_id: OrderId
    symbol: Symbol
    side: Side
    cumulative_filled: Qty
    last_fill_qty: Qty
    last_fill_price: Price
    remaining: Qty
    reject_reason: RejectReason
    ts: Timestamp
    def __init__(self, exec_type: _Optional[_Union[ExecType, str]] = ..., order_id: _Optional[_Union[OrderId, _Mapping]] = ..., symbol: _Optional[_Union[Symbol, _Mapping]] = ..., side: _Optional[_Union[Side, str]] = ..., cumulative_filled: _Optional[_Union[Qty, _Mapping]] = ..., last_fill_qty: _Optional[_Union[Qty, _Mapping]] = ..., last_fill_price: _Optional[_Union[Price, _Mapping]] = ..., remaining: _Optional[_Union[Qty, _Mapping]] = ..., reject_reason: _Optional[_Union[RejectReason, str]] = ..., ts: _Optional[_Union[Timestamp, _Mapping]] = ...) -> None: ...

class Level(_message.Message):
    __slots__ = ("price", "qty")
    PRICE_FIELD_NUMBER: _ClassVar[int]
    QTY_FIELD_NUMBER: _ClassVar[int]
    price: Price
    qty: Qty
    def __init__(self, price: _Optional[_Union[Price, _Mapping]] = ..., qty: _Optional[_Union[Qty, _Mapping]] = ...) -> None: ...

class BookSnapshot(_message.Message):
    __slots__ = ("symbol", "bids", "asks", "seq", "ts")
    SYMBOL_FIELD_NUMBER: _ClassVar[int]
    BIDS_FIELD_NUMBER: _ClassVar[int]
    ASKS_FIELD_NUMBER: _ClassVar[int]
    SEQ_FIELD_NUMBER: _ClassVar[int]
    TS_FIELD_NUMBER: _ClassVar[int]
    symbol: Symbol
    bids: _containers.RepeatedCompositeFieldContainer[Level]
    asks: _containers.RepeatedCompositeFieldContainer[Level]
    seq: int
    ts: Timestamp
    def __init__(self, symbol: _Optional[_Union[Symbol, _Mapping]] = ..., bids: _Optional[_Iterable[_Union[Level, _Mapping]]] = ..., asks: _Optional[_Iterable[_Union[Level, _Mapping]]] = ..., seq: _Optional[int] = ..., ts: _Optional[_Union[Timestamp, _Mapping]] = ...) -> None: ...
