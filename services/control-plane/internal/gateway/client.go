// Package gateway is a thin client wrapper around the Rust order-gateway gRPC service.
//
// It owns a grpc.ClientConn and exposes PlaceOrder, CancelOrder, SubscribeBook
// (server-streaming) and HealthCheck so HTTP handlers do not need to touch the
// raw gRPC stub.

package gateway

import (
	"context"
	"fmt"
	"log/slog"

	"google.golang.org/grpc"
	"google.golang.org/grpc/credentials/insecure"

	pb "github.com/atlas-mars/control-plane/internal/pb/atlas/v1"
)

// Client is a thin wrapper around the ControlPlane gRPC stub.
type Client struct {
	conn   *grpc.ClientConn
	stub   pb.ControlPlaneClient
	target string
}

// Dial connects to the Rust order-gateway at target.
//
// The connection is insecure by default for local development; production
// deployments should use mTLS.
func Dial(ctx context.Context, target string) (*Client, error) {
	// grpc.NewClient is the recommended entry point in v1.65+ and replaces the
	// deprecated DialContext.
	conn, err := grpc.NewClient(
		target,
		grpc.WithTransportCredentials(insecure.NewCredentials()),
	)
	if err != nil {
		return nil, fmt.Errorf("dial %s: %w", target, err)
	}
	return &Client{
		conn:   conn,
		stub:   pb.NewControlPlaneClient(conn),
		target: target,
	}, nil
}

// Close releases the underlying gRPC connection.
func (c *Client) Close() error {
	return c.conn.Close()
}

// Stub returns the underlying gRPC stub for callers that need direct access.
func (c *Client) Stub() pb.ControlPlaneClient {
	return c.stub
}

// HealthCheck probes the gateway.
func (c *Client) HealthCheck(ctx context.Context) (*pb.HealthCheckResponse, error) {
	return c.stub.HealthCheck(ctx, &pb.HealthCheckRequest{})
}

// PlaceOrder forwards a place-order request.
func (c *Client) PlaceOrder(ctx context.Context, req *pb.PlaceOrderRequest) (*pb.PlaceOrderResponse, error) {
	slog.Debug("PlaceOrder forward", "symbol", req.Symbol.GetValue())
	return c.stub.PlaceOrder(ctx, req)
}

// CancelOrder forwards a cancel-order request.
func (c *Client) CancelOrder(ctx context.Context, req *pb.CancelOrderRequest) (*pb.CancelOrderResponse, error) {
	return c.stub.CancelOrder(ctx, req)
}

// ToggleKillSwitch forwards a kill-switch toggle.
func (c *Client) ToggleKillSwitch(ctx context.Context, on bool, actor string) (*pb.ToggleKillSwitchResponse, error) {
	return c.stub.ToggleKillSwitch(ctx, &pb.ToggleKillSwitchRequest{On: on, Actor: actor})
}
