<?php

/*
 * The letters of cases.json, rendered by Laravel as a notification's email
 * is: its MailMessage, its text and its HTML, as Laravel's mailer renders
 * them. The Go and Rust kits' letters are held to what this writes.
 *
 *   php tests/letters/render.php <a Laravel app's folder>
 */

$base = $argv[1] ?? '.';
require $base.'/vendor/autoload.php';
$app = require $base.'/bootstrap/app.php';
$app->make(Illuminate\Contracts\Console\Kernel::class)->bootstrap();

$markdown = app(Illuminate\Mail\Markdown::class);
foreach (json_decode(file_get_contents(__DIR__.'/cases.json'), true) as $case) {
    config(['app.name' => $case['app'], 'app.url' => $case['url']]);
    $message = new Illuminate\Notifications\Messages\MailMessage;
    foreach ($case['lines'] as $line) {
        $message->line($line);
    }
    if (isset($case['action'])) {
        $message->action(...$case['action']);
    }
    foreach ($case['outro'] ?? [] as $line) {
        $message->line($line);
    }
    file_put_contents(__DIR__."/{$case['name']}.txt", (string) $markdown->renderText($message->markdown, $message->data()));
    file_put_contents(__DIR__."/{$case['name']}.html", (string) $markdown->render($message->markdown, $message->data()));
}
