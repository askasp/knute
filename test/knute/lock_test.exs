defmodule Knute.LockTest do
  use ExUnit.Case
  alias Knute.Lock

  test "Lock module exports required functions" do
    Code.ensure_loaded!(Lock)
    assert function_exported?(Lock, :acquire, 1)
    assert function_exported?(Lock, :release, 1)
    assert function_exported?(Lock, :locked?, 1)
  end
end
