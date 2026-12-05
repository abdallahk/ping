<?php

namespace Tests\Feature;

use App\Domains\Sales\Jobs\PruneDrafts;
use App\Domains\Sales\Jobs\SendReceipt;
use App\Domains\Sales\Models\Customer;
use App\Domains\Sales\Models\Order;
use App\Domains\Analytics\Models\PageView;
use App\Models\User;
use Illuminate\Console\Scheduling\Schedule;
use Illuminate\Foundation\Testing\RefreshDatabase;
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
