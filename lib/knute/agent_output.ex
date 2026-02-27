defmodule Knute.AgentOutput do
  @moduledoc "Owns ETS table for agent stdout ring buffers. Public reads, GenServer writes."
  use GenServer

  @table :knute_agent_output
  @ring_size Knute.Config.output_ring_size()

  def start_link(_opts) do
    GenServer.start_link(__MODULE__, [], name: __MODULE__)
  end

  # Public API — direct ETS reads (no GenServer bottleneck)

  def get_output(issue_number, limit \\ 100) do
    ring_size = get_ring_size()
    write_pos = get_write_pos(issue_number)
    count = min(limit, write_pos)
    start = rem(write_pos - count + ring_size, ring_size)

    for i <- 0..(count - 1)//1 do
      idx = rem(start + i, ring_size)
      case :ets.lookup(@table, {issue_number, :line, idx}) do
        [{_, line}] -> line
        [] -> ""
      end
    end
  end

  def get_status(issue_number) do
    case :ets.lookup(@table, {issue_number, :status}) do
      [{_, status}] -> status
      [] -> nil
    end
  end

  def list_sessions do
    # Get all unique issue numbers that have a status
    :ets.match(@table, {{:"$1", :status}, :"$2"})
    |> Enum.map(fn [issue_number, status] ->
      %{issue_number: issue_number, status: status}
    end)
  end

  # GenServer API — writes go through the GenServer

  def append(issue_number, line) do
    GenServer.cast(__MODULE__, {:append, issue_number, line})
  end

  def set_status(issue_number, status) do
    GenServer.cast(__MODULE__, {:set_status, issue_number, status})
  end

  def clear(issue_number) do
    GenServer.cast(__MODULE__, {:clear, issue_number})
  end

  # GenServer callbacks

  @impl true
  def init(_) do
    table = :ets.new(@table, [:named_table, :public, :set, read_concurrency: true])
    {:ok, %{table: table}}
  end

  @impl true
  def handle_cast({:append, issue_number, line}, state) do
    ring_size = get_ring_size()
    pos = get_write_pos(issue_number)
    idx = rem(pos, ring_size)
    :ets.insert(@table, {{issue_number, :line, idx}, line})
    :ets.insert(@table, {{issue_number, :write_pos}, pos + 1})
    {:noreply, state}
  end

  def handle_cast({:set_status, issue_number, status}, state) do
    :ets.insert(@table, {{issue_number, :status}, status})
    {:noreply, state}
  end

  def handle_cast({:clear, issue_number}, state) do
    ring_size = get_ring_size()
    :ets.delete(@table, {issue_number, :status})
    :ets.delete(@table, {issue_number, :write_pos})
    for i <- 0..(ring_size - 1), do: :ets.delete(@table, {issue_number, :line, i})
    {:noreply, state}
  end

  defp get_write_pos(issue_number) do
    case :ets.lookup(@table, {issue_number, :write_pos}) do
      [{_, pos}] -> pos
      [] -> 0
    end
  end

  defp get_ring_size do
    Application.get_env(:knute, :output_ring_size, @ring_size)
  end
end
