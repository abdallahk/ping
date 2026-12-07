<?php

namespace Tests\Feature;

use App\Domains\Analytics\Models\PageView;
use App\Domains\Sales\Actions\AddItem;
use App\Domains\Sales\Actions\Revenue;
use App\Domains\Sales\Jobs\PruneDrafts;
use App\Domains\Sales\Jobs\SendReceipt;
use App\Domains\Sales\Models\Customer;
use App\Domains\Sales\Models\Order;
use App\Domains\Sales\Models\OrderItem;
use App\Domains\Sales\Notifications\OrderPaid;
use App\Domains\Sales\Notifications\OrderShipped;
use App\Models\User;
use Illuminate\Console\Scheduling\Schedule;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Support\Facades\Notification;
use Illuminate\Support\Facades\Queue;
use Laravel\Sanctum\Sanctum;
use Tests\TestCase;

class HighlevelTest extends TestCase
{
    use RefreshDatabase;

    // Both connections are in-memory databases under test.
    protected $connectionsToTransact = [null, 'analytics'];

    private function user(?string $role = null): User
    {
        $user = User::factory()->create();
        $user->role = $role;
        $user->save();

        return $user;
    }

    public function test_a_caller_registers_signs_in_and_out(): void
    {
        $account = ['name' => 'Ada', 'email' => 'ada@example.com', 'password' => 'correct horse battery', 'password_confirmation' => 'correct horse battery'];
        $this->postJson('/api/v1/auth/register', ['email' => 'nope'])
            ->assertStatus(422)
            ->assertJsonValidationErrors(['name', 'email', 'password']);
        $registered = $this->postJson('/api/v1/auth/register', $account)
            ->assertStatus(201)
            ->assertJsonPath('data.user.email', 'ada@example.com')
            ->assertJsonMissingPath('data.user.password');
        $this->assertNotEmpty($registered->json('data.token'));
        $this->postJson('/api/v1/auth/register', $account)->assertStatus(422)->assertJsonValidationErrors(['email']);

        $this->postJson('/api/v1/auth/login', ['email' => 'ada@example.com', 'password' => 'wrong'])
            ->assertStatus(422)
            ->assertJsonValidationErrors(['email']);
        $token = $this->postJson('/api/v1/auth/login', ['email' => 'ada@example.com', 'password' => 'correct horse battery', 'device_name' => 'phone'])
            ->assertStatus(200)
            ->json('data.token');
        $this->assertDatabaseHas('personal_access_tokens', ['name' => 'phone']);

        // The token is what identifies the caller from here on.
        $this->getJson('/api/v1/auth/me')->assertStatus(401);
        $this->withToken($token)->getJson('/api/v1/auth/me')
            ->assertStatus(200)
            ->assertJsonPath('data.name', 'Ada')
            ->assertJsonPath('data.role', null);
        $this->withToken($token)->getJson('/api/v1/customers')->assertStatus(200);

        // Signing out ends that session only.
        $this->withToken($token)->postJson('/api/v1/auth/logout')->assertStatus(204);
        $this->assertDatabaseMissing('personal_access_tokens', ['name' => 'phone']);
        $this->assertDatabaseCount('personal_access_tokens', 1);
        $this->app['auth']->forgetGuards();
        $this->withToken($token)->getJson('/api/v1/auth/me')->assertStatus(401);
        $this->withToken($registered->json('data.token'))->getJson('/api/v1/auth/me')->assertStatus(200);
    }

    public function test_sign_in_attempts_are_limited(): void
    {
        foreach (range(1, 6) as $attempt) {
            $this->postJson('/api/v1/auth/login', ['email' => 'ada@example.com', 'password' => 'guess'])->assertStatus(422);
        }
        $this->postJson('/api/v1/auth/login', ['email' => 'ada@example.com', 'password' => 'guess'])->assertStatus(429);
    }

    public function test_lists_are_searched(): void
    {
        Sanctum::actingAs($staff = $this->user('admin'));
        $ada = Customer::create(['name' => 'Ada Lovelace', 'email' => 'ada@example.com']);
        $alan = Customer::create(['name' => 'Alan Turing', 'email' => 'alan@example.org']);
        foreach ([['A-1', 'paid', 30, 'gift wrap', $ada], ['A-2', 'draft', 10, 'Gift receipt', $ada], ['B-1', 'paid', 20, null, $alan], ['B-2', 'paid', 5, 'wrap as a gift', $alan]] as [$number, $status, $total, $note, $customer]) {
            Order::create(['number' => $number, 'status' => $status, 'total' => $total, 'note' => $note, 'customer_id' => $customer->id, 'owner_id' => $staff->id]);
        }

        // A search looks in the fields the model names, whatever the case.
        $this->getJson('/api/v1/customers?search=lovelace')
            ->assertStatus(200)
            ->assertJsonCount(1, 'data')
            ->assertJsonPath('data.0.name', 'Ada Lovelace');
        $this->getJson('/api/v1/customers?search=example.org')->assertJsonPath('data.*.name', ['Alan Turing']);
        $this->getJson('/api/v1/customers?search=nobody')->assertStatus(200)->assertJsonCount(0, 'data');
        // `status` is not one of them.
        $this->getJson('/api/v1/orders?search=paid')->assertStatus(200)->assertJsonCount(0, 'data');

        // It takes the list's filters, sorts and pages, and loads the same relations.
        $this->getJson('/api/v1/orders?search=gift')->assertJsonCount(3, 'data')->assertJsonPath('meta.total', 3);
        $this->getJson('/api/v1/orders?search=gift&status=paid&sort=-total')
            ->assertJsonPath('data.*.number', ['A-1', 'B-2'])
            ->assertJsonPath('data.0.customer.name', 'Ada Lovelace');
        $this->getJson("/api/v1/orders?search=gift&customer={$alan->id}")->assertJsonPath('data.*.number', ['B-2']);
        $this->getJson('/api/v1/orders?search=gift&sort=total&per_page=2&page=2')
            ->assertJsonPath('data.*.number', ['A-1'])
            ->assertJsonPath('meta.last_page', 2);

        // Without a search the list is as it was.
        $this->getJson('/api/v1/orders?status=paid&sort=total')->assertJsonPath('data.*.number', ['B-2', 'B-1', 'A-1']);
    }

    public function test_a_filter_of_the_wrong_kind_is_the_callers_mistake(): void
    {
        Sanctum::actingAs($this->user('admin'));

        $this->getJson('/api/v1/orders?status=lost')->assertStatus(422)->assertJsonValidationErrors(['status']);
        $this->getJson('/api/v1/orders?customer=abc')->assertStatus(422)->assertJsonValidationErrors(['customer']);
        $this->getJson('/api/v1/orders?status=&customer=')->assertStatus(200);
    }

    public function test_guests_are_turned_away(): void
    {
        $this->getJson('/api/v1/customers')->assertStatus(401);
    }

    public function test_policy_decides_who_may_create(): void
    {
        $data = ['name' => 'Ada', 'email' => 'ada@example.com'];

        Sanctum::actingAs($this->user());
        $this->postJson('/api/v1/customers', $data)->assertStatus(403);

        Sanctum::actingAs($this->user('staff'));
        $this->postJson('/api/v1/customers', $data)
            ->assertStatus(201)
            ->assertJsonPath('data.name', 'Ada');
    }

    public function test_validation_comes_from_the_spec(): void
    {
        Sanctum::actingAs($this->user('admin'));
        Customer::create(['name' => 'Ada', 'email' => 'ada@example.com']);

        $this->postJson('/api/v1/customers', ['name' => str_repeat('x', 121), 'email' => 'ada@example.com'])
            ->assertStatus(422)
            ->assertJsonValidationErrors(['name', 'email']);
    }

    public function test_only_listed_fields_are_exposed(): void
    {
        Sanctum::actingAs($this->user());
        Customer::create(['name' => 'Ada', 'email' => 'ada@example.com']);

        $row = $this->getJson('/api/v1/customers')->assertOk()->json('data.0');
        $this->assertSame(['id', 'name', 'email', 'created_at'], array_keys($row));
    }

    public function test_orders_use_defaults_owners_filters_and_hooks(): void
    {
        Queue::fake();
        $owner = $this->user();
        $customer = Customer::create(['name' => 'Ada', 'email' => 'ada@example.com']);

        Sanctum::actingAs($owner);
        $created = $this->postJson('/api/v1/orders', [
            'number' => 'A-1',
            'customer_id' => $customer->id,
            'owner_id' => $owner->id,
        ])->assertStatus(201)->json('data');

        $this->assertSame('draft', $created['status']);
        $this->assertSame('Ada', $created['customer']['name']);
        Queue::assertPushed(SendReceipt::class);

        // Bad values are refused.
        $this->postJson('/api/v1/orders', [
            'number' => 'A-1', 'status' => 'lost', 'total' => -1, 'customer_id' => 999, 'owner_id' => $owner->id,
        ])->assertStatus(422)->assertJsonValidationErrors(['number', 'status', 'total', 'customer_id']);

        // The owner may see and change it; someone else may not; an admin may.
        $this->getJson("/api/v1/orders/{$created['id']}")->assertOk();
        $this->patchJson("/api/v1/orders/{$created['id']}", ['status' => 'paid'])
            ->assertOk()->assertJsonPath('data.status', 'paid');
        Sanctum::actingAs($this->user());
        $this->getJson("/api/v1/orders/{$created['id']}")->assertStatus(403);
        $this->deleteJson("/api/v1/orders/{$created['id']}")->assertStatus(403);
        Sanctum::actingAs($this->user('admin'));
        $this->getJson("/api/v1/orders/{$created['id']}")->assertOk();

        // Filters and sorting.
        Order::create(['number' => 'A-2', 'total' => 50, 'customer_id' => $customer->id, 'owner_id' => $owner->id]);
        $this->getJson('/api/v1/orders?status=paid')->assertOk()->assertJsonCount(1, 'data');
        $this->getJson('/api/v1/orders?sort=-total')->assertOk()->assertJsonPath('data.0.number', 'A-2');

        $this->deleteJson("/api/v1/orders/{$created['id']}")->assertStatus(204);
        $this->assertSame(1, Order::count());
    }

    public function test_second_connection_and_public_rule(): void
    {
        // `create: public` lets a guest in even though the API uses token auth.
        $this->postJson('/api/v1/page-views', ['path' => '/pricing', 'seen_at' => '2026-12-05 10:00:00'])
            ->assertStatus(201);

        $this->assertSame('analytics', (new PageView)->getConnectionName());
        $this->assertSame(1, PageView::count());
        $this->assertDatabaseHas('page_views', ['path' => '/pricing'], 'analytics');

        // `only list, create`: there is no show route.
        Sanctum::actingAs($this->user('admin'));
        $this->getJson('/api/v1/page-views')->assertOk()->assertJsonCount(1, 'data');
        $this->getJson('/api/v1/page-views/1')->assertStatus(404);
    }

    public function test_an_endpoint_runs_an_action(): void
    {
        Queue::fake();
        Notification::fake();
        $owner = $this->user();
        $customer = Customer::create(['name' => 'Ada', 'email' => 'ada@example.com']);
        $order = Order::create(['number' => 'A-1', 'customer_id' => $customer->id, 'owner_id' => $owner->id]);
        $pay = "/api/v1/orders/{$order->id}/pay";

        // The endpoint has a rule of its own: the owner or an admin.
        $this->postJson($pay)->assertStatus(401);
        Sanctum::actingAs($this->user());
        $this->postJson($pay)->assertStatus(403);
        Sanctum::actingAs($owner);
        $this->postJson('/api/v1/orders/0/pay')->assertStatus(404);

        // A `fail` step answers with its message and its status, and nothing is sent.
        $this->postJson($pay)->assertStatus(422)->assertJsonPath('message', 'An order with nothing on it cannot be paid.');
        Notification::assertNothingSent();

        // What the caller sends is checked against the action's parameters.
        $add = "/api/v1/orders/{$order->id}/add-item";
        $this->postJson($add, ['quantity' => 'two'])
            ->assertStatus(422)
            ->assertJsonValidationErrors(['description', 'quantity', 'unit_price']);
        $this->postJson($add, ['description' => 'Widget', 'quantity' => 2, 'unit_price' => 5.25])
            ->assertOk()
            ->assertJsonPath('data.description', 'Widget')
            ->assertJsonPath('data.quantity', 2);
        $this->assertSame('10.50', $order->refresh()->total);

        // The answer has the shape of the model's resource, relations included.
        $this->postJson($pay)
            ->assertOk()
            ->assertJsonPath('data.status', 'paid')
            ->assertJsonPath('data.customer.name', 'Ada');
        Notification::assertSentTo($customer, OrderPaid::class, fn (OrderPaid $sent) => $sent->order->is($order));
        Queue::assertPushed(SendReceipt::class, fn (SendReceipt $job) => $job->order->is($order));

        $this->postJson($pay)->assertStatus(409)->assertJsonPath('message', 'Order A-1 is not a draft.');
        $this->postJson($add, ['description' => 'Late', 'quantity' => 1, 'unit_price' => 1])->assertStatus(409);
    }

    public function test_an_action_that_fails_leaves_nothing_behind(): void
    {
        $owner = $this->user();
        $customer = Customer::create(['name' => 'Ada', 'email' => 'ada@example.com']);
        $order = Order::create(['number' => 'A-1', 'customer_id' => $customer->id, 'owner_id' => $owner->id]);
        Sanctum::actingAs($owner);

        // The line is written before the limit is checked; the refusal takes it back out.
        $this->postJson("/api/v1/orders/{$order->id}/add-item", ['description' => 'Yacht', 'quantity' => 1, 'unit_price' => 10000.01])
            ->assertStatus(422)
            ->assertJsonPath('message', 'An order cannot come to more than 10000.');
        $this->assertSame(0, OrderItem::count());
        $this->assertSame('0.00', $order->refresh()->total);

        // Called from code, an action is a class with one method.
        $item = app(AddItem::class)->handle($order, 'Dinghy', 2, '4999.99');
        $this->assertTrue($item->order->is($order));
        $this->assertSame('9999.98', $order->refresh()->total);
    }

    public function test_actions_query_loop_and_notify(): void
    {
        $owner = $this->user();
        $customer = Customer::create(['name' => 'Ada', 'email' => 'ada@example.com']);
        foreach (['A-1' => 'paid', 'A-2' => 'paid', 'A-3' => 'draft'] as $number => $status) {
            Order::create(['number' => $number, 'status' => $status, 'total' => 10, 'customer_id' => $customer->id, 'owner_id' => $owner->id]);
        }
        Order::where('number', 'A-1')->update(['created_at' => now()->subYear()]);

        // An endpoint on the collection is not read as a record's id.
        Sanctum::actingAs($owner);
        $this->getJson('/api/v1/orders/revenue')->assertStatus(403);
        $this->postJson('/api/v1/orders/ship-paid')->assertStatus(403);
        Sanctum::actingAs($this->user('admin'));
        $this->getJson('/api/v1/orders/revenue')->assertOk()->assertJsonPath('data', fn ($sum) => (float) $sum === 20.0);
        $this->getJson('/api/v1/orders/revenue?since='.now()->subMonth()->toDateString())
            ->assertOk()->assertJsonPath('data', fn ($sum) => (float) $sum === 10.0);
        $this->getJson('/api/v1/orders/revenue?since=soon')->assertStatus(422)->assertJsonValidationErrors(['since']);
        $this->assertSame(20.0, (float) app(Revenue::class)->handle(null));

        // Each paid order is shipped, and whoever took it is told: by mail and in the database.
        $this->postJson('/api/v1/orders/ship-paid')->assertOk()->assertJsonPath('data', 2);
        $this->assertSame(['shipped', 'shipped', 'draft'], Order::orderBy('number')->pluck('status')->all());
        $this->assertSame(2, $owner->notifications()->count());
        $kept = $owner->notifications()->get()->map(fn ($n) => $n->data['number'])->sort()->values()->all();
        $this->assertSame(['A-1', 'A-2'], $kept);
        $this->assertSame(OrderShipped::class, $owner->notifications()->first()->type);
        $this->postJson('/api/v1/orders/ship-paid')->assertOk()->assertJsonPath('data', 0);
    }

    public function test_jobs_call_native_functions(): void
    {
        $customer = Customer::create(['name' => 'Ada', 'email' => 'ada@example.com']);
        $owner = $this->user();
        Order::create(['number' => 'OLD', 'customer_id' => $customer->id, 'owner_id' => $owner->id]);
        Order::query()->update(['created_at' => now()->subDays(40)]);
        Order::create(['number' => 'NEW', 'customer_id' => $customer->id, 'owner_id' => $owner->id]);

        PruneDrafts::dispatchSync();

        $this->assertSame(['NEW'], Order::pluck('number')->all());
    }

    public function test_schedules_are_registered(): void
    {
        $events = collect(app(Schedule::class)->events())->filter(
            fn ($event) => str_starts_with((string) $event->description, 'highlevel:')
        )->values();

        $this->assertCount(2, $events);
        $this->assertSame('0 2 * * *', $events[0]->expression);
        $this->assertSame('0 9 * * 1', $events[1]->expression);
        $this->assertSame('Europe/London', (string) $events[1]->timezone);
    }
}
