<?php

// Call the generated API and hold every answer against the generated OpenAPI
// document: the status must be one the operation declares, and the body must
// have the shape the document gives for it.

require __DIR__.'/boot.php';

use App\Models\User;
use Illuminate\Http\Request;
use Illuminate\Http\UploadedFile;

$doc = json_decode(file_get_contents(getcwd().'/openapi/v1.json'), true);
check(($doc['openapi'] ?? null) === '3.1.0', 'openapi/v1.json is an OpenAPI 3.1 document');

$resolve = function (array $schema) use ($doc, &$resolve): array {
    if (! isset($schema['$ref'])) {
        return $schema;
    }
    [, , $kind, $name] = explode('/', $schema['$ref']);

    return $resolve($doc['components'][$kind][$name] ?? throw new RuntimeException("unresolved {$schema['$ref']}"));
};

// What is wrong with a value, by the parts of JSON Schema the document uses.
$wrong = function (array $schema, mixed $value, string $at) use (&$wrong, $resolve): array {
    $schema = $resolve($schema);
    $is = fn (string $type) => match ($type) {
        'null' => $value === null,
        // A file is sent as a part of a form: a string of bytes.
        'string' => is_string($value) || $value instanceof UploadedFile,
        'integer' => is_int($value),
        'number' => is_int($value) || is_float($value),
        'boolean' => is_bool($value),
        'array' => is_array($value) && array_is_list($value),
        'object' => is_array($value) && ($value === [] || ! array_is_list($value)),
    };
    $types = (array) ($schema['type'] ?? []);
    if ($types !== [] && ! array_filter($types, $is)) {
        return ["{$at} is ".json_encode($value).', not '.implode(' or ', $types)];
    }
    if ($value === null) {
        return [];
    }
    $out = [];
    if (isset($schema['enum']) && ! in_array($value, $schema['enum'], true)) {
        $out[] = "{$at} is ".json_encode($value).', not one of '.json_encode($schema['enum']);
    }
    foreach ($schema['required'] ?? [] as $key) {
        if (! is_array($value) || ! array_key_exists($key, $value)) {
            $out[] = "{$at}.{$key} is missing";
        }
    }
    foreach ($schema['properties'] ?? [] as $key => $inner) {
        if (is_array($value) && array_key_exists($key, $value)) {
            array_push($out, ...$wrong($inner, $value[$key], "{$at}.{$key}"));
        }
    }
    if (isset($schema['items']) && is_array($value)) {
        foreach ($value as $i => $item) {
            array_push($out, ...$wrong($schema['items'], $item, "{$at}[{$i}]"));
        }
    }

    return $out;
};

$kernel = $app->make(Illuminate\Contracts\Http\Kernel::class);
$seen = [];

// One call, checked against the document. Returns the decoded body.
$call = function (string $method, string $uri, ?array $body, ?string $token, int $expect) use ($doc, $kernel, $resolve, $wrong, $app, &$seen): ?array {
    $path = preg_replace('#/\d+(?=/|$)#', '/{id}', strtok($uri, '?'));
    $operation = $doc['paths'][$path][strtolower($method)] ?? null;
    check($operation !== null, "{$method} {$path} is in the document");
    // An operation that takes files takes a form; any other, JSON.
    $form = isset($operation['requestBody']['content']['multipart/form-data']);
    if ($body !== null && $expect < 400) {
        $input = $operation['requestBody']['content'][$form ? 'multipart/form-data' : 'application/json']['schema'] ?? null;
        $problems = $input === null ? ['the operation takes no body'] : $wrong($input, $body, 'request');
        check($problems === [], "what {$operation['operationId']} is sent fits its request schema".($problems ? ': '.implode('; ', $problems) : ''));
    }

    $server = ['HTTP_ACCEPT' => 'application/json', 'CONTENT_TYPE' => $form ? 'multipart/form-data' : 'application/json'];
    if ($token !== null) {
        $server['HTTP_AUTHORIZATION'] = "Bearer {$token}";
    }
    // Each call is a caller of its own.
    $app['auth']->forgetGuards();
    if ($form) {
        $files = array_filter($body ?? [], fn ($value) => $value instanceof UploadedFile);
        $request = Request::create($uri, $method, array_diff_key($body ?? [], $files), files: $files, server: $server);
    } else {
        $request = Request::create($uri, $method, server: $server, content: $body === null ? null : json_encode($body));
    }
    $response = $kernel->handle($request);
    $status = $response->getStatusCode();
    $content = $response->getContent();
    if ($status !== $expect) {
        check(false, "{$method} {$uri} answers {$expect} (got {$status}: ".substr($content, 0, 300).')');
    }
    $declared = $operation['responses'][(string) $status] ?? null;
    check($declared !== null, "{$operation['operationId']} declares {$status}");
    $declared = $resolve($declared);
    $schema = $declared['content']['application/json']['schema'] ?? null;
    $decoded = $content === '' ? null : json_decode($content, true);
    if ($schema === null) {
        check($content === '', "{$operation['operationId']} {$status} has no body");
    } else {
        $problems = $wrong($schema, $decoded, 'body');
        check($problems === [], "{$operation['operationId']} {$status} has the documented shape".($problems ? ': '.implode('; ', $problems) : ''));
    }
    $seen[$operation['operationId']] = true;

    return $decoded;
};

// Signing in.
$account = ['name' => 'Ada', 'email' => 'ada@example.com', 'password' => 'correct horse battery', 'password_confirmation' => 'correct horse battery'];
$call('POST', '/api/v1/auth/register', $account, null, 201);
$call('POST', '/api/v1/auth/register', $account, null, 422);
$call('POST', '/api/v1/auth/login', ['email' => 'ada@example.com', 'password' => 'wrong'], null, 422);
$guest = $call('POST', '/api/v1/auth/login', ['email' => 'ada@example.com', 'password' => 'correct horse battery', 'device_name' => 'phone'], null, 200)['data']['token'];
$call('GET', '/api/v1/auth/me', null, null, 401);
$call('GET', '/api/v1/auth/me', null, $guest, 200);

$staff = User::forceCreate(['name' => 'Staff', 'email' => 'staff@example.com', 'password' => 'x', 'role' => 'admin']);
$admin = $staff->createToken('contract')->plainTextToken;

// Customers: every operation, and every way it can be refused.
$call('POST', '/api/v1/customers', ['name' => 'Grace', 'email' => 'grace@example.com'], $guest, 403);
$customer = $call('POST', '/api/v1/customers', ['name' => 'Grace', 'email' => 'grace@example.com'], $admin, 201)['data']['id'];
$call('POST', '/api/v1/customers', ['name' => '', 'email' => 'grace@example.com'], $admin, 422);
$call('GET', '/api/v1/customers?search=grace&sort=-name&per_page=1', null, $admin, 200);
$call('GET', "/api/v1/customers/{$customer}", null, $admin, 200);
$call('GET', '/api/v1/customers/999999', null, $admin, 404);
$call('PATCH', "/api/v1/customers/{$customer}", ['name' => 'Grace Hopper'], $admin, 200);

// Orders: a relation in the response, an optional field, filters.
$order = $call('POST', '/api/v1/orders', ['number' => 'A-1', 'total' => 19.9, 'customer_id' => $customer, 'owner_id' => $staff->id], $admin, 201)['data']['id'];
$call('POST', '/api/v1/orders', ['number' => 'A-2', 'status' => 'paid', 'total' => 5, 'note' => 'gift', 'customer_id' => $customer, 'owner_id' => $staff->id], $admin, 201);
$call('GET', "/api/v1/orders?search=gift&status=paid&customer={$customer}&sort=-total", null, $admin, 200);
$call('GET', '/api/v1/orders?status=lost', null, $admin, 422);
$call('GET', "/api/v1/orders/{$order}", null, $admin, 200);
$call('PATCH', "/api/v1/orders/{$order}", ['status' => 'shipped', 'note' => null], $admin, 200);
$item = $call('POST', '/api/v1/order-items', ['description' => 'Widget', 'quantity' => 2, 'unit_price' => 5.25, 'order_id' => $order], $admin, 201)['data']['id'];
$call('GET', '/api/v1/order-items', null, $admin, 200);
$call('GET', "/api/v1/order-items/{$item}", null, $admin, 200);
$call('PATCH', "/api/v1/order-items/{$item}", ['quantity' => 3], $admin, 200);
$call('DELETE', "/api/v1/order-items/{$item}", null, $admin, 204);

// Endpoints of the app's own: an action behind a rule, its inputs, what it gives back and how it refuses.
$draft = $call('POST', '/api/v1/orders', ['number' => 'A-3', 'customer_id' => $customer, 'owner_id' => $staff->id], $admin, 201)['data']['id'];
$call('POST', "/api/v1/orders/{$draft}/pay", null, null, 401);
$call('POST', "/api/v1/orders/{$draft}/pay", null, $guest, 403);
$call('POST', "/api/v1/orders/{$draft}/pay", null, $admin, 422);
$call('POST', "/api/v1/orders/{$draft}/add-item", ['description' => 'Widget'], $admin, 422);
$call('POST', "/api/v1/orders/{$draft}/add-item", ['description' => 'Widget', 'quantity' => 2, 'unit_price' => 5.25], $admin, 200);
$call('POST', "/api/v1/orders/{$draft}/pay", null, $admin, 200);
$call('POST', "/api/v1/orders/{$draft}/pay", null, $admin, 409);
$call('POST', "/api/v1/orders/{$draft}/add-item", ['description' => 'Late', 'quantity' => 1, 'unit_price' => 1], $admin, 409);
$call('POST', '/api/v1/orders/999999/pay', null, $admin, 404);
$call('GET', "/api/v1/orders/{$draft}/receipt", null, $guest, 403);
$call('GET', "/api/v1/orders/{$draft}/receipt", null, $admin, 200);
$call('GET', '/api/v1/orders/revenue', null, $guest, 403);
$call('GET', '/api/v1/orders/revenue?since=2020-01-01', null, $admin, 200);
$call('GET', '/api/v1/orders/revenue?since=soon', null, $admin, 422);
$call('POST', '/api/v1/orders/ship-paid', null, $admin, 200);
$call('DELETE', "/api/v1/orders/{$order}", null, $admin, 204);
$call('DELETE', "/api/v1/customers/{$customer}", null, $guest, 403);

// Products take a form, as they hold files: each operation, with a file sent.
$pdf = fn (string $name) => UploadedFile::fake()->create($name, 1, 'application/pdf');
$call('POST', '/api/v1/products', ['name' => 'Lamp', 'labels' => ['new']], null, 401);
$call('POST', '/api/v1/products', ['name' => 'Lamp'], $admin, 422);
$product = $call('POST', '/api/v1/products', ['name' => 'Lamp', 'body' => '<p>Bright</p>', 'labels' => ['new', 'gift'], 'specs' => ['color' => 'red'], 'manual' => $pdf('manual.pdf')], $admin, 201)['data']['id'];
$call('GET', '/api/v1/products', null, $admin, 200);
$call('GET', "/api/v1/products/{$product}", null, $admin, 200);
$call('GET', '/api/v1/products/999999', null, $admin, 404);
$call('PATCH', "/api/v1/products/{$product}", ['name' => 'Desk lamp', 'manual' => $pdf('second.pdf')], $admin, 200);
$call('DELETE', "/api/v1/products/{$product}", null, $admin, 204);

// A public operation takes a guest, and a token when one is sent.
$call('POST', '/api/v1/page-views', ['path' => '/pricing', 'seen_at' => '2026-03-01T10:00:00Z'], null, 201);
$call('GET', '/api/v1/page-views', null, $admin, 200);

// Signing out, and running into the limit on sign-in attempts.
$call('POST', '/api/v1/auth/logout', null, $guest, 204);
$call('GET', '/api/v1/auth/me', null, $guest, 401);
foreach (range(1, 6) as $attempt) {
    $status = $kernel->handle(Request::create('/api/v1/auth/login', 'POST', server: ['HTTP_ACCEPT' => 'application/json', 'CONTENT_TYPE' => 'application/json'], content: '{"email":"ada@example.com","password":"guess"}'))->getStatusCode();
    if ($status === 429) {
        break;
    }
}
$call('POST', '/api/v1/auth/login', ['email' => 'ada@example.com', 'password' => 'guess'], null, 429);

$all = [];
foreach ($doc['paths'] as $item) {
    foreach ($item as $operation) {
        $all[] = $operation['operationId'];
    }
}
$missed = array_values(array_diff($all, array_keys($seen)));
check($missed === [], 'every operation in the document was called'.($missed ? ': not '.implode(', ', $missed) : ''));
