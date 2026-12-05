<?php

use App\Domains\Sales\Models\Order;

return function (int $older_than_days): int {
    return Order::where('status', 'draft')
        ->where('created_at', '<', now()->subDays($older_than_days))
        ->delete();
};
