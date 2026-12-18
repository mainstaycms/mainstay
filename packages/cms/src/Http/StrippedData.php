<?php

namespace Mainstay\Http;

use Illuminate\Foundation\Http\Middleware\ConvertEmptyStringsToNull;
use Illuminate\Foundation\Http\Middleware\TrimStrings;
use Illuminate\Http\Request;
use Mainstay\Fields\Blocks;
use Mainstay\Fields\Content;
use Mainstay\Fields\RichText;
use Mainstay\Mainstay;

/*
 | A write's data as the REST routes take it, for every way in to share one
 | rule. TrimStrings and ConvertEmptyStringsToNull strip every string of a
 | body, and a document's text nodes are strings: "Hello " before a bold
 | "world" would be stored as "Helloworld". So each document is put back as
 | sent, but for a content naming blocks, whose blocks keep their attrs as
 | stripped, their data being fields of their own.
 */
class StrippedData
{
    /* For data no request middleware has seen, as MCP's: stripped by the
       same two middleware the REST routes run, then its documents put back. */
    public static function of(string $type, array $sent): array
    {
        $request = new Request(request: ['data' => $sent]);

        foreach ([TrimStrings::class, ConvertEmptyStringsToNull::class] as $middleware) {
            app($middleware)->handle($request, fn () => null);
        }

        $stripped = $request->request->all('data');

        return array_replace($stripped, self::documents($type, $sent, $stripped));
    }

    /* A string a route reads from its query or its body, as the routes read it:
       stripped at both ends and null where blank. */
    public static function text(mixed $sent): ?string
    {
        if (! is_string($sent)) {
            return null;
        }

        $request = new Request(query: ['text' => $sent]);

        foreach ([TrimStrings::class, ConvertEmptyStringsToNull::class] as $middleware) {
            app($middleware)->handle($request, fn () => null);
        }

        return $request->query->get('text');
    }

    /* Each document in `$stripped` as `$sent` held it. */
    public static function documents(string $type, array $sent, array $stripped): array
    {
        $class = app(Mainstay::class)->registered()[$type] ?? null;

        if ($class === null) {
            return [];
        }

        $documents = [];

        foreach (app(Mainstay::class)->fields($class) as $name => $field) {
            if (! $field instanceof RichText || ! array_key_exists($name, $stripped) || ! is_array($sent[$name] ?? null)) {
                continue;
            }

            $blocks = $field instanceof Content ? $field->listing() : null;
            $documents[$name] = $blocks === null ? $sent[$name] : self::withStrippedBlocks($sent[$name], $stripped[$name], $blocks);
        }

        return $documents;
    }

    /*
     | A node as sent, each block among its children given the attrs the
     | request stripped, and the children of each block the same, through the
     | blocks it names inside it. The two trees have one shape: stripping
     | changes strings, never the nodes holding them.
     */
    private static function withStrippedBlocks(mixed $sent, mixed $stripped, ?Blocks $blocks): mixed
    {
        if (! is_array($sent) || ! is_array($sent['content'] ?? null) || ! is_array($stripped) || ! is_array($stripped['content'] ?? null)) {
            return $sent;
        }

        foreach ($sent['content'] as $index => $node) {
            $strippedNode = $stripped['content'][$index] ?? null;

            if (! is_array($node) || ($node['type'] ?? null) !== 'block' || ! is_array($strippedNode) || ! array_key_exists('attrs', $strippedNode)) {
                continue;
            }

            $block = $blocks?->block($strippedNode['attrs']);
            $node['attrs'] = self::blockAttrs($node['attrs'] ?? null, $strippedNode['attrs'], $block);
            $sent['content'][$index] = self::withStrippedBlocks($node, $strippedNode, $block === null ? null : app(Mainstay::class)->innerBlocks($block));
        }

        return $sent;
    }

    /* A block's attrs as stripped, but for a rich text field in its data,
       which is a document and so taken as sent. */
    private static function blockAttrs(mixed $sent, mixed $stripped, ?string $block): mixed
    {
        if ($block === null || ! is_array($sent) || ! is_array($stripped) || ! is_array($sent['data'] ?? null) || ! is_array($stripped['data'] ?? null)) {
            return $stripped;
        }

        foreach (app(Mainstay::class)->fields($block) as $name => $field) {
            if ($field instanceof RichText && array_key_exists($name, $stripped['data']) && is_array($sent['data'][$name] ?? null)) {
                $stripped['data'][$name] = $sent['data'][$name];
            }
        }

        return $stripped;
    }
}
