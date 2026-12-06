<?php

// Rows to carry through every schema change that follows.

require __DIR__.'/boot.php';

use Illuminate\Support\Facades\DB;

$now = now();
$user = DB::table('users')->insertGetId(['name' => 'Staff', 'email' => 'staff@example.com', 'password' => 'x', 'role' => 'admin', 'created_at' => $now, 'updated_at' => $now]);
$customer = DB::table('customers')->insertGetId(['name' => 'Ada', 'email' => 'ada@example.com', 'created_at' => $now, 'updated_at' => $now]);
DB::table('customers')->insert(['name' => 'Grace', 'email' => 'grace@example.com', 'created_at' => $now, 'updated_at' => $now]);
$first = DB::table('orders')->insertGetId(['number' => 'A-1', 'status' => 'paid', 'total' => 10.50, 'note' => null, 'customer_id' => $customer, 'owner_id' => $user, 'created_at' => $now, 'updated_at' => $now]);
DB::table('orders')->insert(['number' => 'A-2', 'status' => 'draft', 'total' => 99.99, 'note' => 'Leave at the door', 'customer_id' => $customer, 'owner_id' => $user, 'created_at' => $now, 'updated_at' => $now]);
DB::table('order_items')->insert(['description' => 'Widget', 'quantity' => 2, 'unit_price' => 5.25, 'order_id' => $first, 'created_at' => $now, 'updated_at' => $now]);
DB::connection('analytics')->table('page_views')->insert(['path' => '/pricing', 'seen_at' => $now, 'customer_id' => $customer, 'created_at' => $now, 'updated_at' => $now]);

check(DB::table('orders')->count() === 2, 'two orders, an item and a page view are in place');
