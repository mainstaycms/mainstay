<?php

namespace Mainstay\Http;

use Closure;
use Illuminate\Auth\Access\AuthorizationException;
use Illuminate\Database\RecordNotFoundException;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;
use Illuminate\Http\Response;
use Illuminate\Validation\ValidationException;
use JsonException;
use Mainstay\Api\Operations;
use Mainstay\Auth\Gate;
use Mainstay\Database\BadQuery;
use Mainstay\Database\ContentStore;
use Mainstay\Fields\Blocks;
use Mainstay\Fields\Content;
use Mainstay\Fields\RichText;
use Mainstay\Mainstay;

/*
 | The API over HTTP: each route one of Operations, its arguments from the
 | query string for a read and from the JSON body for a write -- `data`,
 | keyed by the fields' names, and `locale` -- and every refusal answered
 | as JSON with its status.
 */
class ApiController
{
    /* Past any body PHP's parser takes, which gives up long before it. */
    private const PARSED = 100_000;

    public function __construct(private Operations $operations) {}

    public function schema(): JsonResponse
    {
        return $this->answer(fn () => $this->operations->schema());
    }

    public function types(): JsonResponse
    {
        return $this->answer(fn () => ['data' => $this->operations->types()]);
    }

    public function type(string $type): JsonResponse
    {
        return $this->answer(fn () => $this->operations->describe($type));
    }

    /* `where` is the query layer's own, as JSON: `{"status": "live",
       "readingMinutes": {">": 3}}`. */
    public function index(Request $request, string $type): JsonResponse
    {
        return $this->answer(fn () => $this->operations->find(
            $type,
            where: $this->json($request->query('where')),
            sort: (string) $request->query('sort', ''),
            page: $this->integer($request, 'page') ?? 1,
            perPage: $this->integer($request, 'perPage') ?? 15,
            locale: $request->query('locale'),
            depth: $this->integer($request, 'depth'),
        ));
    }

    public function show(Request $request, string $type, int $id): JsonResponse
    {
        return $this->answer(fn () => $this->operations->get($type, $id, $request->query('locale'), $this->integer($request, 'depth')));
    }

    /* No path is a list or anything but UTF-8, so either finds nothing, as an
       empty one does, rather than reaching the 404 that repeats it. */
    public function path(Request $request): JsonResponse
    {
        $uri = $request->query('uri', '');

        return $this->answer(fn () => $this->operations->path(is_string($uri) && mb_check_encoding($uri, 'UTF-8') ? $uri : '', $request->query('locale'), $this->integer($request, 'depth')));
    }

    public function store(Request $request, string $type): JsonResponse
    {
        return $this->answer(fn () => $this->operations->create($type, $this->data($request, $type), $request->input('locale')), 201);
    }

    public function update(Request $request, string $type, int $id): JsonResponse
    {
        return $this->answer(fn () => $this->operations->update($type, $id, $this->data($request, $type), $request->input('locale')));
    }

    public function destroy(string $type, int $id): JsonResponse|Response
    {
        return $this->answer(fn () => $this->operations->trash($type, $id));
    }

    public function global(Request $request, string $type): JsonResponse
    {
        return $this->answer(fn () => $this->operations->global($type, $request->query('locale'), $this->integer($request, 'depth')));
    }

    public function saveGlobal(Request $request, string $type): JsonResponse
    {
        return $this->answer(fn () => $this->operations->saveGlobal($type, $this->data($request, $type), $request->input('locale')));
    }

    public function draftOf(Request $request): JsonResponse
    {
        return $this->answer(fn () => $this->operations->draftOf((string) $request->query('type', ''), $this->integer($request, 'entry'), $request->query('locale')));
    }

    public function draft(Request $request, int $id): JsonResponse
    {
        return $this->answer(fn () => $this->operations->draft($id, $request->query('locale')));
    }

    /* None at all, where the draft is left changing nothing. */
    public function saveDraft(Request $request): JsonResponse|Response
    {
        return $this->answer(fn () => $this->operations->saveDraft(
            (string) $request->input('type', ''),
            $this->data($request, (string) $request->input('type', '')),
            $this->integer($request, 'entry'),
            $this->integer($request, 'draft'),
            $request->input('locale'),
        ));
    }

    public function publish(int $id): JsonResponse
    {
        return $this->answer(fn () => $this->operations->publish($id));
    }

    public function discard(int $id): JsonResponse|Response
    {
        return $this->answer(fn () => $this->operations->discard($id));
    }

    /* The operation's answer, or its refusal: nobody refused is told a
       token would help, as Bearer asks. */
    private function answer(Closure $operation, int $status = 200): JsonResponse|Response
    {
        try {
            $result = $operation();
        } catch (AuthorizationException $exception) {
            return Gate::user() === null
                ? response()->json(['message' => Operations::NOBODY], 401, ['WWW-Authenticate' => 'Bearer'])
                : response()->json(['message' => $exception->getMessage()], 403);
        } catch (RecordNotFoundException $exception) {
            return response()->json(['message' => $exception->getMessage()], 404);
        } catch (ValidationException $exception) {
            return response()->json(['message' => $exception->getMessage(), 'errors' => $exception->errors()], 422);
        } catch (BadQuery $exception) {
            return response()->json(['message' => $exception->getMessage()], 422);
        }

        /* Encoded here: response()->json() takes no depth. */
        return $result === null
            ? response()->noContent()
            : new JsonResponse(json_encode($result, JSON_THROW_ON_ERROR, Operations::ENCODING_DEPTH), $status, json: true);
    }

    /* What to write: an object keyed by the fields' names. The shape is not
       judged here -- that would answer an unauthorized caller before the
       operation authorizes, telling them what to send. A non-object is wrapped
       so its lone integer key names no field: the write's own validation,
       which runs only once the operation has authorized, then refuses it as it
       always did, while an empty object stays the no-op it always was. */
    private function data(Request $request, string $type): array
    {
        $this->refuseTooDeep($request);

        $data = $request->input('data');

        return is_array($data) ? array_replace($data, $this->documents($request, $type, $data)) : [$data];
    }

    /*
     | A body past the 512 levels PHP reads holds nothing to the request, which
     | would answer it as naming no type or field. Read again past them, only
     | to name the field that is too deep.
     */
    private function refuseTooDeep(Request $request): void
    {
        if (! $request->isJson() || json_decode($request->getContent()) !== null || json_last_error() !== JSON_ERROR_DEPTH) {
            return;
        }

        $data = json_decode($request->getContent(), true, self::PARSED)['data'] ?? null;
        $messages = [];

        foreach (is_array($data) ? $data : [] as $name => $value) {
            json_decode((string) json_encode($value, depth: self::PARSED), depth: ContentStore::NESTING);

            if (json_last_error() === JSON_ERROR_DEPTH) {
                $messages[$name] = "The {$name} field nests deeper than can be stored.";
            }
        }

        throw ValidationException::withMessages($messages ?: ['data' => 'The body nests deeper than can be read.']);
    }

    /*
     | Each document in `$data` as the body sent it. TrimStrings strips every
     | string of a JSON body, and a document's text nodes are strings: "Hello "
     | before a bold "world" would be stored as "Helloworld". A content whose
     | type names blocks keeps its blocks' attrs as stripped, their data being
     | fields of their own.
     */
    private function documents(Request $request, string $type, array $data): array
    {
        $class = app(Mainstay::class)->registered()[$type] ?? null;
        $sent = $class === null || ! $request->isJson() ? null : json_decode($request->getContent(), true)['data'] ?? null;

        if (! is_array($sent)) {
            return [];
        }

        $documents = [];

        foreach (app(Mainstay::class)->fields($class) as $name => $field) {
            if (! $field instanceof RichText || ! array_key_exists($name, $data) || ! is_array($sent[$name] ?? null)) {
                continue;
            }

            $blocks = $field instanceof Content ? $field->listing() : null;
            $documents[$name] = $blocks === null ? $sent[$name] : $this->withStrippedBlocks($sent[$name], $data[$name], $blocks);
        }

        return $documents;
    }

    /*
     | A node as sent, each block among its children given the attrs the
     | request stripped, and the children of each block the same, through the
     | blocks it names inside it. The two trees have one shape: stripping
     | changes strings, never the nodes holding them.
     */
    private function withStrippedBlocks(mixed $sent, mixed $stripped, ?Blocks $blocks): mixed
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
            $node['attrs'] = $this->blockAttrs($node['attrs'] ?? null, $strippedNode['attrs'], $block);
            $sent['content'][$index] = $this->withStrippedBlocks($node, $strippedNode, $block === null ? null : app(Mainstay::class)->innerBlocks($block));
        }

        return $sent;
    }

    /* A block's attrs as stripped, but for a rich text field in its data,
       which is a document and so taken as sent. */
    private function blockAttrs(mixed $sent, mixed $stripped, ?string $block): mixed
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

    private function json(mixed $value): array
    {
        if ($value === null || $value === '') {
            return [];
        }

        try {
            $decoded = is_string($value) ? json_decode($value, true, flags: JSON_THROW_ON_ERROR) : null;
        } catch (JsonException $exception) {
            throw new BadQuery("`where` is not JSON: {$exception->getMessage()}.");
        }

        return is_array($decoded) ? $decoded : throw new BadQuery('`where` is a JSON object of conditions by field.');
    }

    /* A whole number from the query string or the body, or null where none
       is given. */
    private function integer(Request $request, string $key): ?int
    {
        $value = $request->input($key);

        if ($value === null || $value === '') {
            return null;
        }

        return filter_var($value, FILTER_VALIDATE_INT) !== false ? (int) $value : throw new BadQuery("`{$key}` is a whole number; ".json_encode($value).' is not one.');
    }
}
