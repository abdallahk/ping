<?php

// Search through the generated API, answered by a real Meilisearch.
// Run with SCOUT_DRIVER=meilisearch after `scout:sync-index-settings`.

require __DIR__.'/boot.php';

use App\Domains\Sales\Models\Customer;
use App\Domains\Sales\Models\Order;
use App\Models\User;
use Illuminate\Http\Request;
use Illuminate\Support\Facades\Http;

check(config('scout.driver') === 'meilisearch', 'searches go to Meilisearch');

$engine = fn () => Http::withToken(config('scout.meilisearch.key'))->baseUrl(config('scout.meilisearch.host'));

// Meilisearch takes changes in the background; wait until it has none left.
$settled = function () use ($engine): void {
    for ($i = 0; $i < 200; $i++) {
        $tasks = $engine()->get('/tasks', ['statuses' => 'enqueued,processing', 'limit' => 1])->throw()->json();
        if (($tasks['total'] ?? count($tasks['results'])) === 0) {
            $failed = $engine()->get('/tasks', ['statuses' => 'failed', 'limit' => 1])->throw()->json('results');
            check($failed === [], 'Meilisearch took every change'.($failed ? ': '.json_encode($failed[0]['error']) : ''));

            return;
        }
        usleep(50_000);
    }
    check(false, 'Meilisearch finished indexing');
};

$staff = User::forceCreate(['name' => 'Staff', 'email' => 'staff@example.com', 'password' => 'x', 'role' => 'admin']);
$token = $staff->createToken('e2e')->plainTextToken;
$ada = Customer::create(['name' => 'Ada Lovelace', 'email' => 'ada@example.com']);
$alan = Customer::create(['name' => 'Alan Turing', 'email' => 'alan@example.org']);
$orders = [];
foreach ([['A-1', 'paid', 30, 'gift wrap', $ada], ['A-2', 'draft', 10, 'Gift receipt', $ada], ['B-1', 'paid', 20, null, $alan], ['B-2', 'paid', 5, 'wrap as a gift', $alan]] as [$number, $status, $total, $note, $customer]) {
    $orders[$number] = Order::create(['number' => $number, 'status' => $status, 'total' => $total, 'note' => $note, 'customer_id' => $customer->id, 'owner_id' => $staff->id]);
}
$settled();

// The API, called the way a client calls it.
$kernel = $app->make(Illuminate\Contracts\Http\Kernel::class);
$get = function (string $uri) use ($kernel, $token): array {
    $request = Request::create($uri, 'GET', server: ['HTTP_ACCEPT' => 'application/json', 'HTTP_AUTHORIZATION' => "Bearer {$token}"]);
    $response = $kernel->handle($request);
    if ($response->getStatusCode() !== 200) {
        check(false, "GET {$uri} answered {$response->getStatusCode()}: ".substr($response->getContent(), 0, 400));
    }

    return json_decode($response->getContent(), true);
};
$numbers = fn (array $body) => array_column($body['data'], 'number');
$names = fn (array $body) => array_column($body['data'], 'name');

$prefix = config('scout.prefix');
$indexes = array_column($engine()->get('/indexes')->throw()->json('results'), 'uid');
check(in_array("{$prefix}customers", $indexes) && in_array("{$prefix}orders", $indexes), 'each searchable model has an index');
$settings = $engine()->get("/indexes/{$prefix}orders/settings")->throw()->json();
check($settings['searchableAttributes'] === ['number', 'note'], 'the index is searched by the fields the model names');
// Meilisearch lists these in its own order.
$same = fn (array $a, array $b) => array_diff($a, $b) === [] && array_diff($b, $a) === [];
// A tie after a sort is broken by id, so the index sorts by it too.
check($same($settings['filterableAttributes'], ['status', 'customer_id']) && $same($settings['sortableAttributes'], ['total', 'created_at', 'id']), 'and filtered and sorted by the fields the controller names, and by id for a tie');

check($names($get('/api/v1/customers?search=lovelase')) === ['Ada Lovelace'], 'a search forgives a typo');
check($names($get('/api/v1/customers?search=tur')) === ['Alan Turing'], 'and finds a word from its beginning');
check($get('/api/v1/customers?search=nobody')['data'] === [], 'a search can find nothing');
check($get('/api/v1/orders?search=paid')['data'] === [], 'a field the model does not name is not searched');

$gifts = $get('/api/v1/orders?search=gift');
$found = $numbers($gifts);
sort($found);
check($found === ['A-1', 'A-2', 'B-2'] && $gifts['meta']['total'] === 3, 'a search finds every match and counts them');
$paid = $get('/api/v1/orders?search=gift&status=paid&sort=-total');
check($numbers($paid) === ['A-1', 'B-2'], 'a search takes a filter and a sort');
check($paid['data'][0]['customer']['name'] === 'Ada Lovelace', 'and loads the relations the resource shows');
check($numbers($get("/api/v1/orders?search=gift&customer={$alan->id}")) === ['B-2'], 'a search takes a filter on a relation');
check($numbers($get('/api/v1/orders?search=gift&sort=total')) === ['B-2', 'A-2', 'A-1'], 'a sort that is asked for comes before how well a record matches');
$page = $get('/api/v1/orders?search=gift&sort=total&per_page=2&page=2');
check($numbers($page) === ['A-1'] && $page['meta']['last_page'] === 2, 'a search is paged');
check($numbers($get('/api/v1/orders?status=paid&sort=total')) === ['B-2', 'B-1', 'A-1'], 'a list without a search still comes from the database');

// The index follows the records.
$orders['B-1']->update(['note' => 'gift for a friend']);
$orders['A-2']->delete();
$settled();
$found = $numbers($get('/api/v1/orders?search=gift'));
sort($found);
check($found === ['A-1', 'B-1', 'B-2'], 'a changed record is found by its new text, and a deleted one is gone');
