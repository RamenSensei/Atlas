from atlas.v1 import types_pb2 as _types_pb2
from google.protobuf.internal import containers as _containers
from google.protobuf import descriptor as _descriptor
from google.protobuf import message as _message
from collections.abc import Iterable as _Iterable, Mapping as _Mapping
from typing import ClassVar as _ClassVar, Optional as _Optional, Union as _Union

DESCRIPTOR: _descriptor.FileDescriptor

class PlaceOrderRequest(_message.Message):
    __slots__ = ("client_id", "symbol", "side", "order_type", "tif", "price", "qty")
    CLIENT_ID_FIELD_NUMBER: _ClassVar[int]
    SYMBOL_FIELD_NUMBER: _ClassVar[int]
    SIDE_FIELD_NUMBER: _ClassVar[int]
    ORDER_TYPE_FIELD_NUMBER: _ClassVar[int]
    TIF_FIELD_NUMBER: _ClassVar[int]
    PRICE_FIELD_NUMBER: _ClassVar[int]
    QTY_FIELD_NUMBER: _ClassVar[int]
    client_id: _types_pb2.ClientOrderId
    symbol: _types_pb2.Symbol
    side: _types_pb2.Side
    order_type: _types_pb2.OrderType
    tif: _types_pb2.TimeInForce
    price: _types_pb2.Price
    qty: _types_pb2.Qty
    def __init__(self, client_id: _Optional[_Union[_types_pb2.ClientOrderId, _Mapping]] = ..., symbol: _Optional[_Union[_types_pb2.Symbol, _Mapping]] = ..., side: _Optional[_Union[_types_pb2.Side, str]] = ..., order_type: _Optional[_Union[_types_pb2.OrderType, str]] = ..., tif: _Optional[_Union[_types_pb2.TimeInForce, str]] = ..., price: _Optional[_Union[_types_pb2.Price, _Mapping]] = ..., qty: _Optional[_Union[_types_pb2.Qty, _Mapping]] = ...) -> None: ...

class PlaceOrderResponse(_message.Message):
    __slots__ = ("order_id", "initial_report")
    ORDER_ID_FIELD_NUMBER: _ClassVar[int]
    INITIAL_REPORT_FIELD_NUMBER: _ClassVar[int]
    order_id: _types_pb2.OrderId
    initial_report: _types_pb2.ExecutionReport
    def __init__(self, order_id: _Optional[_Union[_types_pb2.OrderId, _Mapping]] = ..., initial_report: _Optional[_Union[_types_pb2.ExecutionReport, _Mapping]] = ...) -> None: ...

class CancelOrderRequest(_message.Message):
    __slots__ = ("order_id", "client_id")
    ORDER_ID_FIELD_NUMBER: _ClassVar[int]
    CLIENT_ID_FIELD_NUMBER: _ClassVar[int]
    order_id: _types_pb2.OrderId
    client_id: _types_pb2.ClientOrderId
    def __init__(self, order_id: _Optional[_Union[_types_pb2.OrderId, _Mapping]] = ..., client_id: _Optional[_Union[_types_pb2.ClientOrderId, _Mapping]] = ...) -> None: ...

class CancelOrderResponse(_message.Message):
    __slots__ = ("report",)
    REPORT_FIELD_NUMBER: _ClassVar[int]
    report: _types_pb2.ExecutionReport
    def __init__(self, report: _Optional[_Union[_types_pb2.ExecutionReport, _Mapping]] = ...) -> None: ...

class SubscribeBookRequest(_message.Message):
    __slots__ = ("symbol", "depth")
    SYMBOL_FIELD_NUMBER: _ClassVar[int]
    DEPTH_FIELD_NUMBER: _ClassVar[int]
    symbol: _types_pb2.Symbol
    depth: int
    def __init__(self, symbol: _Optional[_Union[_types_pb2.Symbol, _Mapping]] = ..., depth: _Optional[int] = ...) -> None: ...

class SubscribeFillsRequest(_message.Message):
    __slots__ = ("symbols",)
    SYMBOLS_FIELD_NUMBER: _ClassVar[int]
    symbols: _containers.RepeatedCompositeFieldContainer[_types_pb2.Symbol]
    def __init__(self, symbols: _Optional[_Iterable[_Union[_types_pb2.Symbol, _Mapping]]] = ...) -> None: ...

class GetOrderRequest(_message.Message):
    __slots__ = ("order_id",)
    ORDER_ID_FIELD_NUMBER: _ClassVar[int]
    order_id: _types_pb2.OrderId
    def __init__(self, order_id: _Optional[_Union[_types_pb2.OrderId, _Mapping]] = ...) -> None: ...

class GetOrderResponse(_message.Message):
    __slots__ = ("order",)
    ORDER_FIELD_NUMBER: _ClassVar[int]
    order: _types_pb2.Order
    def __init__(self, order: _Optional[_Union[_types_pb2.Order, _Mapping]] = ...) -> None: ...

class ToggleKillSwitchRequest(_message.Message):
    __slots__ = ("on", "actor")
    ON_FIELD_NUMBER: _ClassVar[int]
    ACTOR_FIELD_NUMBER: _ClassVar[int]
    on: bool
    actor: str
    def __init__(self, on: bool = ..., actor: _Optional[str] = ...) -> None: ...

class ToggleKillSwitchResponse(_message.Message):
    __slots__ = ("current",)
    CURRENT_FIELD_NUMBER: _ClassVar[int]
    current: bool
    def __init__(self, current: bool = ...) -> None: ...

class HealthCheckRequest(_message.Message):
    __slots__ = ()
    def __init__(self) -> None: ...

class HealthCheckResponse(_message.Message):
    __slots__ = ("status", "version")
    STATUS_FIELD_NUMBER: _ClassVar[int]
    VERSION_FIELD_NUMBER: _ClassVar[int]
    status: str
    version: str
    def __init__(self, status: _Optional[str] = ..., version: _Optional[str] = ...) -> None: ...
