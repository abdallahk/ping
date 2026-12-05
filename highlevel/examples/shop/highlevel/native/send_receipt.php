<?php

use App\Domains\Sales\Models\Order;
use Illuminate\Support\Facades\Mail;

return function (Order $order): void {
    Mail::raw("Thank you for order {$order->number}.", function ($message) use ($order): void {
        $message->to($order->customer->email)->subject("Receipt {$order->number}");
    });
};
