defmodule Knute.TUI.Components.Spinner do
  @moduledoc "Animated spinner for running agents."

  @frames ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"]

  def frame(tick) do
    idx = rem(tick, length(@frames))
    Enum.at(@frames, idx)
  end

  def status_icon(status, tick) do
    case status do
      :running -> {frame(tick), :yellow}
      :done -> {"✓", :green}
      :error -> {"✗", :red}
      :queued -> {"◷", :blue}
      _ -> {" ", :default}
    end
  end
end
