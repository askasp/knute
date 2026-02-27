defmodule Knute.CLI do
  @moduledoc "Entry point: TUI <-> tmux attach loop."

  def run(args \\ nil) do
    args =
      args ||
        if Code.ensure_loaded?(Burrito.Util.Args) do
          Burrito.Util.Args.argv()
        else
          System.argv()
        end

    apply_args(args)
    loop()
  end

  defp loop do
    :persistent_term.put(:knute_exit_reason, :quit)

    {:ok, tui_sup} =
      Ratatouille.Runtime.Supervisor.start_link(
        runtime: [
          app: Knute.TUI,
          shutdown: :self,
          quit_events: [{:ch, ?q}, {:key, :ctrl_c}],
          interval: Knute.Config.tui_refresh_interval()
        ]
      )

    :persistent_term.put(:knute_tui_sup, tui_sup)

    ref = Process.monitor(tui_sup)

    receive do
      {:DOWN, ^ref, :process, ^tui_sup, _reason} -> :ok
    end

    case :persistent_term.get(:knute_exit_reason, :quit) do
      {:attach, session_name} ->
        Knute.Tmux.attach(session_name)
        loop()

      :quit ->
        System.halt(0)
    end
  end

  defp apply_args(args) do
    args
    |> parse_args()
    |> Enum.each(fn
      {:max_parallel, n} -> Application.put_env(:knute, :max_parallel, n)
      {:repo, path} -> Application.put_env(:knute, :repo_path, path)
      _ -> :ok
    end)
  end

  defp parse_args(args, acc \\ [])
  defp parse_args([], acc), do: Enum.reverse(acc)

  defp parse_args(["--max-parallel", n | rest], acc) do
    parse_args(rest, [{:max_parallel, String.to_integer(n)} | acc])
  end

  defp parse_args(["--repo", path | rest], acc) do
    parse_args(rest, [{:repo, path} | acc])
  end

  defp parse_args([_ | rest], acc), do: parse_args(rest, acc)
end
