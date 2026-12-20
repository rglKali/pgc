// Compiled by go vet with the generated Go, not run: tests/codegen.rs checks
// that the code is used as its documentation says.
package main

import (
	"context"
	"fmt"

	"codegen/db"

	"github.com/jackc/pgx/v5"
)

func main() {}

// listen prints the people added, until ctx is done.
func listen(ctx context.Context, conn *pgx.Conn) error {
	stop, err := db.PersonAdded(ctx, conn)
	if err != nil {
		return err
	}
	defer func() { _ = stop(context.Background()) }()
	for {
		n, err := conn.WaitForNotification(ctx)
		if err != nil {
			return err
		}
		if n.Channel == db.PersonAddedChannel {
			fmt.Println(n.Payload)
		}
	}
}

var _ = listen
