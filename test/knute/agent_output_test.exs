defmodule Knute.AgentOutputTest do
  use ExUnit.Case

  setup do
    # AgentOutput is started by the application, start it manually for tests
    case GenServer.whereis(Knute.AgentOutput) do
      nil -> start_supervised!(Knute.AgentOutput)
      _pid -> :ok
    end

    # Clean up test data
    on_exit(fn -> Knute.AgentOutput.clear(999) end)
    :ok
  end

  test "append and retrieve output lines" do
    Knute.AgentOutput.append(999, "line 1")
    Knute.AgentOutput.append(999, "line 2")
    Knute.AgentOutput.append(999, "line 3")

    # Give casts time to process
    Process.sleep(10)

    lines = Knute.AgentOutput.get_output(999, 10)
    assert lines == ["line 1", "line 2", "line 3"]
  end

  test "set and get status" do
    Knute.AgentOutput.set_status(999, :running)
    Process.sleep(10)
    assert Knute.AgentOutput.get_status(999) == :running

    Knute.AgentOutput.set_status(999, :done)
    Process.sleep(10)
    assert Knute.AgentOutput.get_status(999) == :done
  end

  test "list_sessions returns sessions with status" do
    Knute.AgentOutput.set_status(999, :running)
    Process.sleep(10)

    sessions = Knute.AgentOutput.list_sessions()
    assert Enum.any?(sessions, fn s -> s.issue_number == 999 end)
  end

  test "clear removes all data for an issue" do
    Knute.AgentOutput.set_status(999, :running)
    Knute.AgentOutput.append(999, "test line")
    Process.sleep(10)

    Knute.AgentOutput.clear(999)
    Process.sleep(10)

    assert Knute.AgentOutput.get_status(999) == nil
    assert Knute.AgentOutput.get_output(999) == []
  end
end
