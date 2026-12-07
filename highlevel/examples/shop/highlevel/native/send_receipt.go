package native

import (
	"context"

	"go.laravel.com/mail"

	"app/internal/highlevel"
	"app/models"
)

// SendReceipt is the native function `send_receipt`, declared in highlevel/ as:
//
//	native fn send_receipt(order: Order)
//
// It emails the order's customer a receipt.
func SendReceipt(ctx context.Context, order *models.Order) error {
	customer, err := highlevel.Related[models.Customer](ctx, order.CustomerID)
	if err != nil || customer == nil {
		return err
	}
	return mail.To(customer).Send(ctx, mail.Message{
		Subject: "Receipt " + order.Number,
		Text:    "Thank you for order " + order.Number + ".",
	})
}
