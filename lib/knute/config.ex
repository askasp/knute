defmodule Knute.Config do
  @moduledoc "Configuration access for Knute."

  def max_parallel, do: Application.get_env(:knute, :max_parallel, 3)
  def issue_poll_interval, do: Application.get_env(:knute, :issue_poll_interval, 30_000)
  def comment_poll_interval, do: Application.get_env(:knute, :comment_poll_interval, 60_000)
  def merge_poll_interval, do: Application.get_env(:knute, :merge_poll_interval, 30_000)
  def agent_check_interval, do: Application.get_env(:knute, :agent_check_interval, 5_000)
  def tui_refresh_interval, do: Application.get_env(:knute, :tui_refresh_interval, 500)
  def agent_label, do: Application.get_env(:knute, :agent_label, "knute")
  def output_ring_size, do: Application.get_env(:knute, :output_ring_size, 1000)
end
