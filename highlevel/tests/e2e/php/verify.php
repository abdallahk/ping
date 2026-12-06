<?php

// Check that the rows seeded at the start are still there, under whatever
// names the schema has at this stage: `seeded`, `renamed`, `changed`, or
// `unchanged` after the changes were rolled back.

require __DIR__.'/boot.php';

use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Schema;

$stage = $argv[1] ?? 'seeded';
$analytics = Schema::connection('analytics');
$views = DB::connection('analytics')->table('page_views');

/** Whether an index with this name is on the table. */
function indexed(string $table, string $name): bool
{
    return collect(Schema::getIndexes($table))->contains(fn ($index) => $index['name'] === $name);
}

if ($stage === 'seeded') {
    check(Schema::hasTable('orders') && ! Schema::hasTable('purchases'), 'the table is `orders` again');
    check(DB::table('orders')->orderBy('id')->pluck('number')->all() === ['A-1', 'A-2'], '`number` holds its values');
    check(DB::table('order_items')->value('order_id') === DB::table('orders')->where('number', 'A-1')->value('id'), 'the item points to its order through `order_id`');
    check(indexed('orders', 'orders_number_unique'), 'the unique index is `orders_number_unique` again');
    check($analytics->hasColumn('page_views', 'customer_id') && $views->count() === 1, 'the page view has `customer_id` again');
    exit(0);
}

check(Schema::hasTable('purchases') && ! Schema::hasTable('orders'), '`orders` is now `purchases`');
check(DB::table('purchases')->orderBy('id')->pluck('reference')->all() === ['A-1', 'A-2'], '`number` is now `reference`, with its values');
check((float) DB::table('purchases')->where('reference', 'A-2')->value('total') === 99.99, 'totals are unchanged');
check(DB::table('order_items')->value('purchase_id') === DB::table('purchases')->where('reference', 'A-1')->value('id'), 'the item points to its purchase through `purchase_id`');
check(indexed('purchases', 'purchases_reference_unique'), 'the unique index followed both renames');
check($analytics->hasColumn('page_views', 'visitor_id') && $views->value('visitor_id') === DB::table('customers')->where('name', 'Ada')->value('id'), 'the page view on the second connection points to its visitor');

// The keys still hold: a row that points nowhere is refused.
$refused = false;
try {
    DB::table('order_items')->insert(['description' => 'Orphan', 'quantity' => 1, 'unit_price' => 1, 'purchase_id' => 999999]);
} catch (Throwable) {
    $refused = true;
}
check($refused, 'the foreign key from items to purchases is enforced');

// The generated models read the same rows.
$purchase = App\Domains\Sales\Models\Purchase::with('items', 'customer', 'owner')->where('reference', 'A-1')->firstOrFail();
check($purchase->items->count() === 1 && $purchase->customer->name === 'Ada' && $purchase->owner->role === 'admin', 'the generated models load the purchase with its relations');

if ($stage === 'renamed' || $stage === 'unchanged') {
    // Rolling a change back cannot know which notes had been empty before it.
    $note = DB::table('purchases')->where('reference', 'A-1')->value('note');
    check($stage === 'renamed' ? $note === null : in_array($note, [null, 'none'], true), 'a missing note was left alone');
    check(indexed('purchases', 'purchases_status_index'), 'the index on `status` is named after the table');
    check(indexed('customers', 'customers_email_unique') && ! indexed('customers', 'customers_name_unique'), '`email` is the unique column');
    exit(0);
}

// changed
check(DB::table('purchases')->where('reference', 'A-1')->value('note') === 'none', 'the missing note got the new default');
check(DB::table('purchases')->where('reference', 'A-2')->value('note') === 'Leave at the door', 'the written note is unchanged');
check(! indexed('purchases', 'purchases_status_index') && indexed('purchases', 'purchases_note_index'), 'the index moved from `status` to `note`');
check(! indexed('customers', 'customers_email_unique') && indexed('customers', 'customers_name_unique'), 'uniqueness moved from `email` to `name`');
DB::table('customers')->insert(['name' => 'Ada 2', 'email' => 'ada@example.com']);
check(DB::table('customers')->where('email', 'ada@example.com')->count() === 2, 'two customers may now share an email');
DB::table('customers')->where('name', 'Ada 2')->delete();
$refused = false;
try {
    DB::table('purchases')->insert(['reference' => 'A-3', 'note' => null, 'customer_id' => $purchase->customer_id, 'owner_id' => $purchase->owner_id]);
} catch (Throwable) {
    $refused = true;
}
check($refused, 'a purchase can no longer be saved without a note');
check(DB::table('order_items')->value('description') === 'Widget', 'the widened description kept its text');
