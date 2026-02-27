defmodule Knute.AgentPool do
  @moduledoc "Enforces max_parallel concurrency, manages queue."
  use GenServer

  def start_link(_opts) do
    GenServer.start_link(__MODULE__, [], name: __MODULE__)
  end

  def request_slot(issue) do
    GenServer.call(__MODULE__, {:request_slot, issue})
  end

  def release_slot(issue_number) do
    GenServer.cast(__MODULE__, {:release_slot, issue_number})
  end

  def queue_position(issue_number) do
    GenServer.call(__MODULE__, {:queue_position, issue_number})
  end

  def active_count do
    GenServer.call(__MODULE__, :active_count)
  end

  # GenServer callbacks

  @impl true
  def init(_) do
    {:ok, %{active: MapSet.new(), queue: :queue.new()}}
  end

  @impl true
  def handle_call({:request_slot, issue}, _from, state) do
    max = Knute.Config.max_parallel()

    if MapSet.size(state.active) < max do
      state = %{state | active: MapSet.put(state.active, issue.number)}
      {:reply, :granted, state}
    else
      queue = :queue.in(issue, state.queue)
      pos = :queue.len(queue)
      {:reply, {:queued, pos}, %{state | queue: queue}}
    end
  end

  def handle_call({:queue_position, issue_number}, _from, state) do
    pos =
      state.queue
      |> :queue.to_list()
      |> Enum.find_index(fn issue -> issue.number == issue_number end)

    {:reply, pos, state}
  end

  def handle_call(:active_count, _from, state) do
    {:reply, MapSet.size(state.active), state}
  end

  @impl true
  def handle_cast({:release_slot, issue_number}, state) do
    state = %{state | active: MapSet.delete(state.active, issue_number)}

    # Dequeue next if there's room
    state = maybe_start_next(state)
    {:noreply, state}
  end

  defp maybe_start_next(state) do
    max = Knute.Config.max_parallel()

    if MapSet.size(state.active) < max and not :queue.is_empty(state.queue) do
      {{:value, issue}, queue} = :queue.out(state.queue)
      state = %{state | queue: queue, active: MapSet.put(state.active, issue.number)}

      # Start the agent
      Knute.Agent.start_for_issue(issue)

      maybe_start_next(state)
    else
      state
    end
  end
end
