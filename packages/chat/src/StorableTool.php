<?php

namespace Mainstay\Chat;

use Illuminate\JsonSchema\JsonSchema;
use Laravel\Ai\Approvals\Approval;
use Laravel\Ai\Contracts\Approvable;
use Laravel\Ai\Contracts\Tool;
use Laravel\Ai\Tools\Request;
use Stringable;

/*
 | A tool as one step of a turn is offered it: a call whose arguments could
 | not be kept is neither run nor held for an Approve, only refused. Every
 | other call is the wrapped tool's, approval and all.
 */
class StorableTool extends GatedTool
{
    /* What StorableCallsMiddleware leaves of a call's arguments. */
    public const TOO_DEEP = ['refused' => 'Arguments nested too deeply to be kept.'];

    /* Under json_encode's 512, less what laravel/ai and a provider's request wrap around a call. */
    private const MAX_DEPTH = 500;

    private const REFUSAL = 'Error: nothing was run or written. The arguments of this call are missing, or nested too deeply to be kept: send them again with less nesting.';

    public function __construct(private readonly Tool $wrapped)
    {
        parent::__construct($wrapped);
    }

    /** @param  array<array-key, mixed>  $value */
    public static function canStore(array $value): bool
    {
        return json_encode($value, depth: self::MAX_DEPTH) !== false;
    }

    public function handle(Request $request): Stringable|string
    {
        return $this->isRefused($request) ? self::REFUSAL : parent::handle($request);
    }

    public function shouldRequestApproval(Request $request): ?Approval
    {
        if ($this->isRefused($request) || ! $this->wrapped instanceof Approvable) {
            return null;
        }

        return $this->wrapped->shouldRequestApproval($request);
    }

    /* Arguments too deep even to be parsed reach the loop as none at all. */
    private function isRefused(Request $request): bool
    {
        return $request->all() === self::TOO_DEEP
            || ($request->all() === [] && isset(JsonSchema::object($this->wrapped->schema(...))->toArray()['required']));
    }
}
